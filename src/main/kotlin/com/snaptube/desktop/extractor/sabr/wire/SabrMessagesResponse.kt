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


/** video_streaming/media_header.proto. header_id is UINT32; lmt and start_data_range are UINT64; the rest of the numeric fields are signed. Nested enum Compression lives in SabrEnums.kt as MediaHeaderCompression. */
data class MediaHeader(
    val header_id: Int? = null,
    val video_id: String? = null,
    val itag: Int? = null,
    val lmt: Long? = null,
    val xtags: String? = null,
    val start_data_range: Long? = null,
    val compression: MediaHeaderCompression? = null,
    val is_init_seg: Boolean? = null,
    val sequence_number: Long? = null,
    val field10: Long? = null,
    val start_ms: Int? = null,
    val duration_ms: Int? = null,
    val format_id: FormatId? = null,
    val content_length: Long? = null,
    val time_range: TimeRange? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        header_id?.let { w.writeTag(1, 0); w.writeUInt32(it) }
        video_id?.let { w.writeTag(2, 2); w.writeString(it) }
        itag?.let { w.writeTag(3, 0); w.writeInt32(it) }
        lmt?.let { w.writeTag(4, 0); w.writeUInt64(it) }
        xtags?.let { w.writeTag(5, 2); w.writeString(it) }
        start_data_range?.let { w.writeTag(6, 0); w.writeUInt64(it) }
        compression?.let { w.writeTag(7, 0); w.writeEnum(it) }
        is_init_seg?.let { w.writeTag(8, 0); w.writeBool(it) }
        sequence_number?.let { w.writeTag(9, 0); w.writeInt64(it) }
        field10?.let { w.writeTag(10, 0); w.writeInt64(it) }
        start_ms?.let { w.writeTag(11, 0); w.writeInt32(it) }
        duration_ms?.let { w.writeTag(12, 0); w.writeInt32(it) }
        format_id?.let { w.writeTag(13, 2); w.writeMessage(it.encode()) }
        content_length?.let { w.writeTag(14, 0); w.writeInt64(it) }
        time_range?.let { w.writeTag(15, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is MediaHeader) return false
        return header_id == other.header_id && video_id == other.video_id && itag == other.itag && lmt == other.lmt && xtags == other.xtags && start_data_range == other.start_data_range && compression == other.compression && is_init_seg == other.is_init_seg && sequence_number == other.sequence_number && field10 == other.field10 && start_ms == other.start_ms && duration_ms == other.duration_ms && format_id == other.format_id && content_length == other.content_length && time_range == other.time_range && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + header_id.hashCode()
        result = 31 * result + video_id.hashCode()
        result = 31 * result + itag.hashCode()
        result = 31 * result + lmt.hashCode()
        result = 31 * result + xtags.hashCode()
        result = 31 * result + start_data_range.hashCode()
        result = 31 * result + compression.hashCode()
        result = 31 * result + is_init_seg.hashCode()
        result = 31 * result + sequence_number.hashCode()
        result = 31 * result + field10.hashCode()
        result = 31 * result + start_ms.hashCode()
        result = 31 * result + duration_ms.hashCode()
        result = 31 * result + format_id.hashCode()
        result = 31 * result + content_length.hashCode()
        result = 31 * result + time_range.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): MediaHeader {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_header_id: Int? = null
            var f_video_id: String? = null
            var f_itag: Int? = null
            var f_lmt: Long? = null
            var f_xtags: String? = null
            var f_start_data_range: Long? = null
            var f_compression: MediaHeaderCompression? = null
            var f_is_init_seg: Boolean? = null
            var f_sequence_number: Long? = null
            var f_field10: Long? = null
            var f_start_ms: Int? = null
            var f_duration_ms: Int? = null
            var f_format_id: FormatId? = null
            var f_content_length: Long? = null
            var f_time_range: TimeRange? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_header_id = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_itag = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_lmt = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_xtags = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_start_data_range = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 0) { f_compression = run { val v = r.readVarint().toInt(); val e = MediaHeaderCompression.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 0) { f_is_init_seg = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 0) { f_sequence_number = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 0) { f_field10 = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    11 -> if (wt == 0) { f_start_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    12 -> if (wt == 0) { f_duration_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    13 -> if (wt == 2) { f_format_id = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    14 -> if (wt == 0) { f_content_length = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    15 -> if (wt == 2) { f_time_range = TimeRange.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return MediaHeader(header_id = f_header_id, video_id = f_video_id, itag = f_itag, lmt = f_lmt, xtags = f_xtags, start_data_range = f_start_data_range, compression = f_compression, is_init_seg = f_is_init_seg, sequence_number = f_sequence_number, field10 = f_field10, start_ms = f_start_ms, duration_ms = f_duration_ms, format_id = f_format_id, content_length = f_content_length, time_range = f_time_range).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/format_initialization_metadata.proto. */
data class FormatInitializationMetadata(
    val video_id: String? = null,
    val format_id: FormatId? = null,
    val end_time_ms: Int? = null,
    val field4: Int? = null,
    val mime_type: String? = null,
    val init_range: Range? = null,
    val index_range: Range? = null,
    val field8: Int? = null,
    val duration_ms: Int? = null,
    val field10: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        video_id?.let { w.writeTag(1, 2); w.writeString(it) }
        format_id?.let { w.writeTag(2, 2); w.writeMessage(it.encode()) }
        end_time_ms?.let { w.writeTag(3, 0); w.writeInt32(it) }
        field4?.let { w.writeTag(4, 0); w.writeInt32(it) }
        mime_type?.let { w.writeTag(5, 2); w.writeString(it) }
        init_range?.let { w.writeTag(6, 2); w.writeMessage(it.encode()) }
        index_range?.let { w.writeTag(7, 2); w.writeMessage(it.encode()) }
        field8?.let { w.writeTag(8, 0); w.writeInt32(it) }
        duration_ms?.let { w.writeTag(9, 0); w.writeInt32(it) }
        field10?.let { w.writeTag(10, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is FormatInitializationMetadata) return false
        return video_id == other.video_id && format_id == other.format_id && end_time_ms == other.end_time_ms && field4 == other.field4 && mime_type == other.mime_type && init_range == other.init_range && index_range == other.index_range && field8 == other.field8 && duration_ms == other.duration_ms && field10 == other.field10 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + video_id.hashCode()
        result = 31 * result + format_id.hashCode()
        result = 31 * result + end_time_ms.hashCode()
        result = 31 * result + field4.hashCode()
        result = 31 * result + mime_type.hashCode()
        result = 31 * result + init_range.hashCode()
        result = 31 * result + index_range.hashCode()
        result = 31 * result + field8.hashCode()
        result = 31 * result + duration_ms.hashCode()
        result = 31 * result + field10.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): FormatInitializationMetadata {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_video_id: String? = null
            var f_format_id: FormatId? = null
            var f_end_time_ms: Int? = null
            var f_field4: Int? = null
            var f_mime_type: String? = null
            var f_init_range: Range? = null
            var f_index_range: Range? = null
            var f_field8: Int? = null
            var f_duration_ms: Int? = null
            var f_field10: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_format_id = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_end_time_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_field4 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_mime_type = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_init_range = Range.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 2) { f_index_range = Range.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 0) { f_field8 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 0) { f_duration_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 0) { f_field10 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return FormatInitializationMetadata(video_id = f_video_id, format_id = f_format_id, end_time_ms = f_end_time_ms, field4 = f_field4, mime_type = f_mime_type, init_range = f_init_range, index_range = f_index_range, field8 = f_field8, duration_ms = f_duration_ms, field10 = f_field10).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/next_request_policy.proto. */
data class NextRequestPolicy(
    val target_audio_readahead_ms: Int? = null,
    val target_video_readahead_ms: Int? = null,
    val backoff_time_ms: Int? = null,
    val playback_cookie: PlaybackCookie? = null,
    val video_id: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        target_audio_readahead_ms?.let { w.writeTag(1, 0); w.writeInt32(it) }
        target_video_readahead_ms?.let { w.writeTag(2, 0); w.writeInt32(it) }
        backoff_time_ms?.let { w.writeTag(4, 0); w.writeInt32(it) }
        playback_cookie?.let { w.writeTag(7, 2); w.writeMessage(it.encode()) }
        video_id?.let { w.writeTag(8, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is NextRequestPolicy) return false
        return target_audio_readahead_ms == other.target_audio_readahead_ms && target_video_readahead_ms == other.target_video_readahead_ms && backoff_time_ms == other.backoff_time_ms && playback_cookie == other.playback_cookie && video_id == other.video_id && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + target_audio_readahead_ms.hashCode()
        result = 31 * result + target_video_readahead_ms.hashCode()
        result = 31 * result + backoff_time_ms.hashCode()
        result = 31 * result + playback_cookie.hashCode()
        result = 31 * result + video_id.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): NextRequestPolicy {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_target_audio_readahead_ms: Int? = null
            var f_target_video_readahead_ms: Int? = null
            var f_backoff_time_ms: Int? = null
            var f_playback_cookie: PlaybackCookie? = null
            var f_video_id: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_target_audio_readahead_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_target_video_readahead_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_backoff_time_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 2) { f_playback_cookie = PlaybackCookie.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return NextRequestPolicy(target_audio_readahead_ms = f_target_audio_readahead_ms, target_video_readahead_ms = f_target_video_readahead_ms, backoff_time_ms = f_backoff_time_ms, playback_cookie = f_playback_cookie, video_id = f_video_id).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/playback_cookie.proto. Re-serialised into the next request as StreamerContext.playback_cookie bytes. */
data class PlaybackCookie(
    val field1: Int? = null,
    val field2: Int? = null,
    val video_fmt: FormatId? = null,
    val audio_fmt: FormatId? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        field1?.let { w.writeTag(1, 0); w.writeInt32(it) }
        field2?.let { w.writeTag(2, 0); w.writeInt32(it) }
        video_fmt?.let { w.writeTag(7, 2); w.writeMessage(it.encode()) }
        audio_fmt?.let { w.writeTag(8, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is PlaybackCookie) return false
        return field1 == other.field1 && field2 == other.field2 && video_fmt == other.video_fmt && audio_fmt == other.audio_fmt && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + field1.hashCode()
        result = 31 * result + field2.hashCode()
        result = 31 * result + video_fmt.hashCode()
        result = 31 * result + audio_fmt.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): PlaybackCookie {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_field1: Int? = null
            var f_field2: Int? = null
            var f_video_fmt: FormatId? = null
            var f_audio_fmt: FormatId? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_field1 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_field2 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 2) { f_video_fmt = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 2) { f_audio_fmt = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return PlaybackCookie(field1 = f_field1, field2 = f_field2, video_fmt = f_video_fmt, audio_fmt = f_audio_fmt).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/sabr_redirect.proto - url is the only field. */
data class SabrRedirect(
    val url: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        url?.let { w.writeTag(1, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SabrRedirect) return false
        return url == other.url && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + url.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): SabrRedirect {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_url: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_url = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return SabrRedirect(url = f_url).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/sabr_error.proto. */
data class SabrError(
    val type: String? = null,
    val code: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        type?.let { w.writeTag(1, 2); w.writeString(it) }
        code?.let { w.writeTag(2, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SabrError) return false
        return type == other.type && code == other.code && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + type.hashCode()
        result = 31 * result + code.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): SabrError {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_type: String? = null
            var f_code: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_type = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_code = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return SabrError(type = f_type, code = f_code).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/reload_player_response.proto. */
data class ReloadPlaybackParams(
    val token: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        token?.let { w.writeTag(1, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ReloadPlaybackParams) return false
        return token == other.token && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + token.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): ReloadPlaybackParams {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_token: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_token = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return ReloadPlaybackParams(token = f_token).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/reload_player_response.proto. */
data class ReloadPlaybackContext(
    val reload_playback_params: ReloadPlaybackParams? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        reload_playback_params?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ReloadPlaybackContext) return false
        return reload_playback_params == other.reload_playback_params && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + reload_playback_params.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): ReloadPlaybackContext {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_reload_playback_params: ReloadPlaybackParams? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_reload_playback_params = ReloadPlaybackParams.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return ReloadPlaybackContext(reload_playback_params = f_reload_playback_params).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/sabr_context_update.proto. Nested enums Scope/WritePolicy live in SabrEnums.kt. */
data class SabrContextUpdate(
    val type: Int? = null,
    val scope: SabrContextUpdateScope? = null,
    val value: ByteArray? = null,
    val send_by_default: Boolean? = null,
    val write_policy: SabrContextUpdateWritePolicy? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        type?.let { w.writeTag(1, 0); w.writeInt32(it) }
        scope?.let { w.writeTag(2, 0); w.writeEnum(it) }
        value?.let { w.writeTag(3, 2); w.writeBytes(it) }
        send_by_default?.let { w.writeTag(4, 0); w.writeBool(it) }
        write_policy?.let { w.writeTag(5, 0); w.writeEnum(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SabrContextUpdate) return false
        return type == other.type && scope == other.scope && WireCodec.bytesEquals(value, other.value) && send_by_default == other.send_by_default && write_policy == other.write_policy && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + type.hashCode()
        result = 31 * result + scope.hashCode()
        result = 31 * result + WireCodec.bytesHash(value)
        result = 31 * result + send_by_default.hashCode()
        result = 31 * result + write_policy.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): SabrContextUpdate {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_type: Int? = null
            var f_scope: SabrContextUpdateScope? = null
            var f_value: ByteArray? = null
            var f_send_by_default: Boolean? = null
            var f_write_policy: SabrContextUpdateWritePolicy? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_type = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_scope = run { val v = r.readVarint().toInt(); val e = SabrContextUpdateScope.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_value = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_send_by_default = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_write_policy = run { val v = r.readVarint().toInt(); val e = SabrContextUpdateWritePolicy.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return SabrContextUpdate(type = f_type, scope = f_scope, value = f_value, send_by_default = f_send_by_default, write_policy = f_write_policy).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/sabr_context_sending_policy.proto. All three lists are repeated INT32: the adapters encode them unpacked (ProtoAdapter.INT32.asRepeated(), no packed adapter anywhere in the proto set); the decoder here accepts BOTH unpacked and packed forms. */
data class SabrContextSendingPolicy(
    val start_policy: List<Int> = emptyList(),
    val stop_policy: List<Int> = emptyList(),
    val discard_policy: List<Int> = emptyList(),
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in start_policy) { w.writeTag(1, 0); w.writeInt32(e) }
        for (e in stop_policy) { w.writeTag(2, 0); w.writeInt32(e) }
        for (e in discard_policy) { w.writeTag(3, 0); w.writeInt32(e) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is SabrContextSendingPolicy) return false
        return start_policy == other.start_policy && stop_policy == other.stop_policy && discard_policy == other.discard_policy && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + start_policy.hashCode()
        result = 31 * result + stop_policy.hashCode()
        result = 31 * result + discard_policy.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): SabrContextSendingPolicy {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_start_policy = mutableListOf<Int>()
            val f_stop_policy = mutableListOf<Int>()
            val f_discard_policy = mutableListOf<Int>()
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> when (wt) {
                        0 -> f_start_policy.add(r.readVarint().toInt())
                        2 -> { val sub = WireReader(r.readBytes()); while (!sub.exhausted) f_start_policy.add(sub.readVarint().toInt()) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                    2 -> when (wt) {
                        0 -> f_stop_policy.add(r.readVarint().toInt())
                        2 -> { val sub = WireReader(r.readBytes()); while (!sub.exhausted) f_stop_policy.add(sub.readVarint().toInt()) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                    3 -> when (wt) {
                        0 -> f_discard_policy.add(r.readVarint().toInt())
                        2 -> { val sub = WireReader(r.readBytes()); while (!sub.exhausted) f_discard_policy.add(sub.readVarint().toInt()) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return SabrContextSendingPolicy(start_policy = f_start_policy, stop_policy = f_stop_policy, discard_policy = f_discard_policy).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/playback_start_policy.proto. */
data class PlaybackStartPolicy(
    val start_min_readahead_policy: PlaybackStartPolicy.ReadaheadPolicy? = null,
    val resume_min_readahead_policy: PlaybackStartPolicy.ReadaheadPolicy? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        start_min_readahead_policy?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        resume_min_readahead_policy?.let { w.writeTag(2, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is PlaybackStartPolicy) return false
        return start_min_readahead_policy == other.start_min_readahead_policy && resume_min_readahead_policy == other.resume_min_readahead_policy && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + start_min_readahead_policy.hashCode()
        result = 31 * result + resume_min_readahead_policy.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** PlaybackStartPolicy.ReadaheadPolicy in the original. */
    data class ReadaheadPolicy(
        val min_bandwidth_bytes_per_sec: Int? = null,
        val min_readahead_ms: Int? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            min_bandwidth_bytes_per_sec?.let { w.writeTag(1, 0); w.writeInt32(it) }
            min_readahead_ms?.let { w.writeTag(2, 0); w.writeInt32(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is PlaybackStartPolicy.ReadaheadPolicy) return false
            return min_bandwidth_bytes_per_sec == other.min_bandwidth_bytes_per_sec && min_readahead_ms == other.min_readahead_ms && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + min_bandwidth_bytes_per_sec.hashCode()
            result = 31 * result + min_readahead_ms.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): PlaybackStartPolicy.ReadaheadPolicy {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_min_bandwidth_bytes_per_sec: Int? = null
                var f_min_readahead_ms: Int? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_min_bandwidth_bytes_per_sec = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_min_readahead_ms = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return ReadaheadPolicy(min_bandwidth_bytes_per_sec = f_min_bandwidth_bytes_per_sec, min_readahead_ms = f_min_readahead_ms).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): PlaybackStartPolicy {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_start_min_readahead_policy: PlaybackStartPolicy.ReadaheadPolicy? = null
            var f_resume_min_readahead_policy: PlaybackStartPolicy.ReadaheadPolicy? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_start_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_resume_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return PlaybackStartPolicy(start_min_readahead_policy = f_start_min_readahead_policy, resume_min_readahead_policy = f_resume_min_readahead_policy).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/request_cancellation_policy.proto. */
data class RequestCancellationPolicy(
    val N0: Int? = null,
    val items: List<RequestCancellationPolicy.Item> = emptyList(),
    val jq: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        N0?.let { w.writeTag(1, 0); w.writeInt32(it) }
        for (e in items) { w.writeTag(2, 2); w.writeMessage(e.encode()) }
        jq?.let { w.writeTag(3, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is RequestCancellationPolicy) return false
        return N0 == other.N0 && items == other.items && jq == other.jq && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + N0.hashCode()
        result = 31 * result + items.hashCode()
        result = 31 * result + jq.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** RequestCancellationPolicy.Item in the original. Field names fR/NK are pre-obfuscated at source and carried as-is. */
    data class Item(
        val fR: Int? = null,
        val NK: Int? = null,
        val minReadaheadMs: Int? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            fR?.let { w.writeTag(1, 0); w.writeInt32(it) }
            NK?.let { w.writeTag(2, 0); w.writeInt32(it) }
            minReadaheadMs?.let { w.writeTag(3, 0); w.writeInt32(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is RequestCancellationPolicy.Item) return false
            return fR == other.fR && NK == other.NK && minReadaheadMs == other.minReadaheadMs && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + fR.hashCode()
            result = 31 * result + NK.hashCode()
            result = 31 * result + minReadaheadMs.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): RequestCancellationPolicy.Item {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_fR: Int? = null
                var f_NK: Int? = null
                var f_minReadaheadMs: Int? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_fR = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_NK = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        3 -> if (wt == 0) { f_minReadaheadMs = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return Item(fR = f_fR, NK = f_NK, minReadaheadMs = f_minReadaheadMs).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): RequestCancellationPolicy {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_N0: Int? = null
            val f_items = mutableListOf<RequestCancellationPolicy.Item>()
            var f_jq: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_N0 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_items.add(RequestCancellationPolicy.Item.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_jq = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return RequestCancellationPolicy(N0 = f_N0, items = f_items, jq = f_jq).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/stream_protection_status.proto. Codes 2 and 3 are the only values the request helper branches on. */
data class StreamProtectionStatus(
    val status: Int? = null,
    val field2: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        status?.let { w.writeTag(1, 0); w.writeInt32(it) }
        field2?.let { w.writeTag(2, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is StreamProtectionStatus) return false
        return status == other.status && field2 == other.field2 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + status.hashCode()
        result = 31 * result + field2.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): StreamProtectionStatus {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_status: Int? = null
            var f_field2: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_status = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_field2 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return StreamProtectionStatus(status = f_status, field2 = f_field2).apply { unknownFields = unk.toByteArray() }
        }
    }
}
