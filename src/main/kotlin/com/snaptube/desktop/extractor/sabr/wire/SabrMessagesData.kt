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


/** dywx/media_data.proto - NOT wire-sent to a server; this is the plugin DataSource open-parameters message. selectStreamTypes is a repeated enum: encoded unpacked, decoded from both packed and unpacked forms; unknown enum values in the list are preserved via unknownFields (see the unknown-enum rule in SabrEnums.kt). */
data class DataParams(
    val url: String? = null,
    val startPosition: Long? = null,
    val endPosition: Long? = null,
    val startTimeMs: Long? = null,
    val length: Long? = null,
    val timeoutMs: Int? = null,
    val selectStreamTypes: List<StreamType> = emptyList(),
    val headers: List<KeyValue> = emptyList(),
    val options: List<KeyValue> = emptyList(),
    val requestMethod: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        url?.let { w.writeTag(1, 2); w.writeString(it) }
        startPosition?.let { w.writeTag(2, 0); w.writeInt64(it) }
        endPosition?.let { w.writeTag(3, 0); w.writeInt64(it) }
        startTimeMs?.let { w.writeTag(4, 0); w.writeInt64(it) }
        length?.let { w.writeTag(5, 0); w.writeInt64(it) }
        timeoutMs?.let { w.writeTag(6, 0); w.writeInt32(it) }
        for (e in selectStreamTypes) { w.writeTag(7, 0); w.writeEnum(e) }
        for (e in headers) { w.writeTag(8, 2); w.writeMessage(e.encode()) }
        for (e in options) { w.writeTag(9, 2); w.writeMessage(e.encode()) }
        requestMethod?.let { w.writeTag(10, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is DataParams) return false
        return url == other.url && startPosition == other.startPosition && endPosition == other.endPosition && startTimeMs == other.startTimeMs && length == other.length && timeoutMs == other.timeoutMs && selectStreamTypes == other.selectStreamTypes && headers == other.headers && options == other.options && requestMethod == other.requestMethod && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + url.hashCode()
        result = 31 * result + startPosition.hashCode()
        result = 31 * result + endPosition.hashCode()
        result = 31 * result + startTimeMs.hashCode()
        result = 31 * result + length.hashCode()
        result = 31 * result + timeoutMs.hashCode()
        result = 31 * result + selectStreamTypes.hashCode()
        result = 31 * result + headers.hashCode()
        result = 31 * result + options.hashCode()
        result = 31 * result + requestMethod.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): DataParams {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_url: String? = null
            var f_startPosition: Long? = null
            var f_endPosition: Long? = null
            var f_startTimeMs: Long? = null
            var f_length: Long? = null
            var f_timeoutMs: Int? = null
            val f_selectStreamTypes = mutableListOf<StreamType>()
            val f_headers = mutableListOf<KeyValue>()
            val f_options = mutableListOf<KeyValue>()
            var f_requestMethod: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_url = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_startPosition = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_endPosition = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_startTimeMs = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_length = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_timeoutMs = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> when (wt) {
                        // K7-A2: unknown enum values are preserved into
                        // unknownFields (as an unpacked element), exactly
                        // like Square Wire, instead of being dropped.
                        0 -> { val v = r.readVarint().toInt(); val e = StreamType.fromValue(v); if (e != null) f_selectStreamTypes.add(e) else unk.write(bytes, start, r.pos - start) }
                        2 -> { val sub = WireReader(r.readBytes()); while (!sub.exhausted) { val v = sub.readVarint().toInt(); val e = StreamType.fromValue(v); if (e != null) f_selectStreamTypes.add(e) else { val w2 = WireWriter(); w2.writeTag(7, 0); w2.writeVarint(v.toLong()); unk.write(w2.toByteArray()) } } }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                    8 -> if (wt == 2) { f_headers.add(KeyValue.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 2) { f_options.add(KeyValue.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 2) { f_requestMethod = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return DataParams(url = f_url, startPosition = f_startPosition, endPosition = f_endPosition, startTimeMs = f_startTimeMs, length = f_length, timeoutMs = f_timeoutMs, selectStreamTypes = f_selectStreamTypes, headers = f_headers, options = f_options, requestMethod = f_requestMethod).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** dywx/media_data.proto. */
data class MediaPacket(
    val streamType: StreamType? = null,
    val startTimeMs: Long? = null,
    val durationMs: Long? = null,
    val totalDurations: Long? = null,
    val offset: Long? = null,
    val sequenceNumber: Int? = null,
    val data: ByteArray? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        streamType?.let { w.writeTag(1, 0); w.writeEnum(it) }
        startTimeMs?.let { w.writeTag(2, 0); w.writeInt64(it) }
        durationMs?.let { w.writeTag(4, 0); w.writeInt64(it) }
        totalDurations?.let { w.writeTag(5, 0); w.writeInt64(it) }
        offset?.let { w.writeTag(6, 0); w.writeInt64(it) }
        sequenceNumber?.let { w.writeTag(7, 0); w.writeInt32(it) }
        data?.let { w.writeTag(8, 2); w.writeBytes(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is MediaPacket) return false
        return streamType == other.streamType && startTimeMs == other.startTimeMs && durationMs == other.durationMs && totalDurations == other.totalDurations && offset == other.offset && sequenceNumber == other.sequenceNumber && WireCodec.bytesEquals(data, other.data) && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + streamType.hashCode()
        result = 31 * result + startTimeMs.hashCode()
        result = 31 * result + durationMs.hashCode()
        result = 31 * result + totalDurations.hashCode()
        result = 31 * result + offset.hashCode()
        result = 31 * result + sequenceNumber.hashCode()
        result = 31 * result + WireCodec.bytesHash(data)
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): MediaPacket {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_streamType: StreamType? = null
            var f_startTimeMs: Long? = null
            var f_durationMs: Long? = null
            var f_totalDurations: Long? = null
            var f_offset: Long? = null
            var f_sequenceNumber: Int? = null
            var f_data: ByteArray? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_streamType = run { val v = r.readVarint().toInt(); val e = StreamType.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_startTimeMs = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_durationMs = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_totalDurations = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_offset = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 0) { f_sequenceNumber = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 2) { f_data = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return MediaPacket(streamType = f_streamType, startTimeMs = f_startTimeMs, durationMs = f_durationMs, totalDurations = f_totalDurations, offset = f_offset, sequenceNumber = f_sequenceNumber, data = f_data).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** dywx/media_data.proto - return value of the SABR DataSource open call. */
data class DataSourceInfo(
    val streamInfos: List<StreamInfo> = emptyList(),
    val contentLength: Long? = null,
    val timeMs: Long? = null,
    val metadata: List<KeyValue> = emptyList(),
    val statusCode: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in streamInfos) { w.writeTag(1, 2); w.writeMessage(e.encode()) }
        contentLength?.let { w.writeTag(2, 0); w.writeInt64(it) }
        timeMs?.let { w.writeTag(3, 0); w.writeInt64(it) }
        for (e in metadata) { w.writeTag(4, 2); w.writeMessage(e.encode()) }
        statusCode?.let { w.writeTag(5, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is DataSourceInfo) return false
        return streamInfos == other.streamInfos && contentLength == other.contentLength && timeMs == other.timeMs && metadata == other.metadata && statusCode == other.statusCode && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + streamInfos.hashCode()
        result = 31 * result + contentLength.hashCode()
        result = 31 * result + timeMs.hashCode()
        result = 31 * result + metadata.hashCode()
        result = 31 * result + statusCode.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): DataSourceInfo {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_streamInfos = mutableListOf<StreamInfo>()
            var f_contentLength: Long? = null
            var f_timeMs: Long? = null
            val f_metadata = mutableListOf<KeyValue>()
            var f_statusCode: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_streamInfos.add(StreamInfo.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_contentLength = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_timeMs = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_metadata.add(KeyValue.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_statusCode = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return DataSourceInfo(streamInfos = f_streamInfos, contentLength = f_contentLength, timeMs = f_timeMs, metadata = f_metadata, statusCode = f_statusCode).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** dywx/media_data.proto. mineType is spelled as generated in the original [sic]. streamId/streamType are REQUIRED in the original. */
data class StreamInfo(
    val streamId: String? = null,
    val streamType: StreamType? = null,
    val mineType: String? = null,
    val quality: String? = null,
    val language: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        streamId?.let { w.writeTag(1, 2); w.writeString(it) }
        streamType?.let { w.writeTag(2, 0); w.writeEnum(it) }
        mineType?.let { w.writeTag(3, 2); w.writeString(it) }
        quality?.let { w.writeTag(4, 2); w.writeString(it) }
        language?.let { w.writeTag(5, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is StreamInfo) return false
        return streamId == other.streamId && streamType == other.streamType && mineType == other.mineType && quality == other.quality && language == other.language && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + streamId.hashCode()
        result = 31 * result + streamType.hashCode()
        result = 31 * result + mineType.hashCode()
        result = 31 * result + quality.hashCode()
        result = 31 * result + language.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): StreamInfo {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_streamId: String? = null
            var f_streamType: StreamType? = null
            var f_mineType: String? = null
            var f_quality: String? = null
            var f_language: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_streamId = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_streamType = run { val v = r.readVarint().toInt(); val e = StreamType.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_mineType = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_quality = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_language = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return StreamInfo(streamId = f_streamId, streamType = f_streamType, mineType = f_mineType, quality = f_quality, language = f_language).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** dywx/media_data.proto. code is REQUIRED in the original. */
data class DataError(
    val code: Int? = null,
    val message: String? = null,
    val details: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        code?.let { w.writeTag(1, 0); w.writeInt32(it) }
        message?.let { w.writeTag(2, 2); w.writeString(it) }
        details?.let { w.writeTag(3, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is DataError) return false
        return code == other.code && message == other.message && details == other.details && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + code.hashCode()
        result = 31 * result + message.hashCode()
        result = 31 * result + details.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): DataError {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_code: Int? = null
            var f_message: String? = null
            var f_details: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_code = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_message = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_details = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return DataError(code = f_code, message = f_message, details = f_details).apply { unknownFields = unk.toByteArray() }
        }
    }
}
