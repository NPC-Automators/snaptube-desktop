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


/** video_streaming/onesie_request.proto. */
data class OnesieRequest(
    val urls: List<String> = emptyList(),
    val client_abr_state: ClientAbrState? = null,
    val innertube_request: InnertubeRequest? = null,
    val onesie_ustreamer_config: ByteArray? = null,
    val max_vp9_height: Int? = null,
    val client_display_height: Int? = null,
    val streamer_context: StreamerContext? = null,
    val request_target: OnesieRequestTarget? = null,
    val buffered_ranges: List<BufferedRange> = emptyList(),
    val reload_playback_params: ReloadPlaybackParams? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in urls) { w.writeTag(1, 2); w.writeString(e) }
        client_abr_state?.let { w.writeTag(2, 2); w.writeMessage(it.encode()) }
        innertube_request?.let { w.writeTag(3, 2); w.writeMessage(it.encode()) }
        onesie_ustreamer_config?.let { w.writeTag(4, 2); w.writeBytes(it) }
        max_vp9_height?.let { w.writeTag(5, 0); w.writeInt32(it) }
        client_display_height?.let { w.writeTag(6, 0); w.writeInt32(it) }
        streamer_context?.let { w.writeTag(10, 2); w.writeMessage(it.encode()) }
        request_target?.let { w.writeTag(13, 0); w.writeEnum(it) }
        for (e in buffered_ranges) { w.writeTag(14, 2); w.writeMessage(e.encode()) }
        reload_playback_params?.let { w.writeTag(15, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is OnesieRequest) return false
        return urls == other.urls && client_abr_state == other.client_abr_state && innertube_request == other.innertube_request && WireCodec.bytesEquals(onesie_ustreamer_config, other.onesie_ustreamer_config) && max_vp9_height == other.max_vp9_height && client_display_height == other.client_display_height && streamer_context == other.streamer_context && request_target == other.request_target && buffered_ranges == other.buffered_ranges && reload_playback_params == other.reload_playback_params && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + urls.hashCode()
        result = 31 * result + client_abr_state.hashCode()
        result = 31 * result + innertube_request.hashCode()
        result = 31 * result + WireCodec.bytesHash(onesie_ustreamer_config)
        result = 31 * result + max_vp9_height.hashCode()
        result = 31 * result + client_display_height.hashCode()
        result = 31 * result + streamer_context.hashCode()
        result = 31 * result + request_target.hashCode()
        result = 31 * result + buffered_ranges.hashCode()
        result = 31 * result + reload_playback_params.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): OnesieRequest {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_urls = mutableListOf<String>()
            var f_client_abr_state: ClientAbrState? = null
            var f_innertube_request: InnertubeRequest? = null
            var f_onesie_ustreamer_config: ByteArray? = null
            var f_max_vp9_height: Int? = null
            var f_client_display_height: Int? = null
            var f_streamer_context: StreamerContext? = null
            var f_request_target: OnesieRequestTarget? = null
            val f_buffered_ranges = mutableListOf<BufferedRange>()
            var f_reload_playback_params: ReloadPlaybackParams? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_urls.add(r.readString()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_client_abr_state = ClientAbrState.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_innertube_request = InnertubeRequest.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_onesie_ustreamer_config = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_max_vp9_height = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_client_display_height = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 2) { f_streamer_context = StreamerContext.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    13 -> if (wt == 0) { f_request_target = run { val v = r.readVarint().toInt(); val e = OnesieRequestTarget.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    14 -> if (wt == 2) { f_buffered_ranges.add(BufferedRange.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    15 -> if (wt == 2) { f_reload_playback_params = ReloadPlaybackParams.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return OnesieRequest(urls = f_urls, client_abr_state = f_client_abr_state, innertube_request = f_innertube_request, onesie_ustreamer_config = f_onesie_ustreamer_config, max_vp9_height = f_max_vp9_height, client_display_height = f_client_display_height, streamer_context = f_streamer_context, request_target = f_request_target, buffered_ranges = f_buffered_ranges, reload_playback_params = f_reload_playback_params).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/innertube_request.proto. Schema only: no encryption implementation exists in the original sources in scope (EXTRACTOR-RE.md s5.2). */
data class InnertubeRequest(
    val context: ByteArray? = null,
    val encrypted_onesie_innertube_request: ByteArray? = null,
    val encrypted_client_key: ByteArray? = null,
    val iv: ByteArray? = null,
    val hmac: ByteArray? = null,
    val reverse_proxy_config: String? = null,
    val serialize_response_as_json: Boolean? = null,
    val enable_ad_placements_preroll: Boolean? = null,
    val enable_compression: Boolean? = null,
    val ustreamer_flags: UstreamerFlags? = null,
    val unencrypted_onesie_innertube_request: ByteArray? = null,
    val use_jsonformatter_to_parse_player_response: Boolean? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        context?.let { w.writeTag(1, 2); w.writeBytes(it) }
        encrypted_onesie_innertube_request?.let { w.writeTag(2, 2); w.writeBytes(it) }
        encrypted_client_key?.let { w.writeTag(5, 2); w.writeBytes(it) }
        iv?.let { w.writeTag(6, 2); w.writeBytes(it) }
        hmac?.let { w.writeTag(7, 2); w.writeBytes(it) }
        reverse_proxy_config?.let { w.writeTag(9, 2); w.writeString(it) }
        serialize_response_as_json?.let { w.writeTag(10, 0); w.writeBool(it) }
        enable_ad_placements_preroll?.let { w.writeTag(13, 0); w.writeBool(it) }
        enable_compression?.let { w.writeTag(14, 0); w.writeBool(it) }
        ustreamer_flags?.let { w.writeTag(15, 2); w.writeMessage(it.encode()) }
        unencrypted_onesie_innertube_request?.let { w.writeTag(16, 2); w.writeBytes(it) }
        use_jsonformatter_to_parse_player_response?.let { w.writeTag(17, 0); w.writeBool(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is InnertubeRequest) return false
        return WireCodec.bytesEquals(context, other.context) && WireCodec.bytesEquals(encrypted_onesie_innertube_request, other.encrypted_onesie_innertube_request) && WireCodec.bytesEquals(encrypted_client_key, other.encrypted_client_key) && WireCodec.bytesEquals(iv, other.iv) && WireCodec.bytesEquals(hmac, other.hmac) && reverse_proxy_config == other.reverse_proxy_config && serialize_response_as_json == other.serialize_response_as_json && enable_ad_placements_preroll == other.enable_ad_placements_preroll && enable_compression == other.enable_compression && ustreamer_flags == other.ustreamer_flags && WireCodec.bytesEquals(unencrypted_onesie_innertube_request, other.unencrypted_onesie_innertube_request) && use_jsonformatter_to_parse_player_response == other.use_jsonformatter_to_parse_player_response && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + WireCodec.bytesHash(context)
        result = 31 * result + WireCodec.bytesHash(encrypted_onesie_innertube_request)
        result = 31 * result + WireCodec.bytesHash(encrypted_client_key)
        result = 31 * result + WireCodec.bytesHash(iv)
        result = 31 * result + WireCodec.bytesHash(hmac)
        result = 31 * result + reverse_proxy_config.hashCode()
        result = 31 * result + serialize_response_as_json.hashCode()
        result = 31 * result + enable_ad_placements_preroll.hashCode()
        result = 31 * result + enable_compression.hashCode()
        result = 31 * result + ustreamer_flags.hashCode()
        result = 31 * result + WireCodec.bytesHash(unencrypted_onesie_innertube_request)
        result = 31 * result + use_jsonformatter_to_parse_player_response.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): InnertubeRequest {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_context: ByteArray? = null
            var f_encrypted_onesie_innertube_request: ByteArray? = null
            var f_encrypted_client_key: ByteArray? = null
            var f_iv: ByteArray? = null
            var f_hmac: ByteArray? = null
            var f_reverse_proxy_config: String? = null
            var f_serialize_response_as_json: Boolean? = null
            var f_enable_ad_placements_preroll: Boolean? = null
            var f_enable_compression: Boolean? = null
            var f_ustreamer_flags: UstreamerFlags? = null
            var f_unencrypted_onesie_innertube_request: ByteArray? = null
            var f_use_jsonformatter_to_parse_player_response: Boolean? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_context = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_encrypted_onesie_innertube_request = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_encrypted_client_key = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_iv = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 2) { f_hmac = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 2) { f_reverse_proxy_config = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 0) { f_serialize_response_as_json = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    13 -> if (wt == 0) { f_enable_ad_placements_preroll = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    14 -> if (wt == 0) { f_enable_compression = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    15 -> if (wt == 2) { f_ustreamer_flags = UstreamerFlags.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    16 -> if (wt == 2) { f_unencrypted_onesie_innertube_request = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    17 -> if (wt == 0) { f_use_jsonformatter_to_parse_player_response = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return InnertubeRequest(context = f_context, encrypted_onesie_innertube_request = f_encrypted_onesie_innertube_request, encrypted_client_key = f_encrypted_client_key, iv = f_iv, hmac = f_hmac, reverse_proxy_config = f_reverse_proxy_config, serialize_response_as_json = f_serialize_response_as_json, enable_ad_placements_preroll = f_enable_ad_placements_preroll, enable_compression = f_enable_compression, ustreamer_flags = f_ustreamer_flags, unencrypted_onesie_innertube_request = f_unencrypted_onesie_innertube_request, use_jsonformatter_to_parse_player_response = f_use_jsonformatter_to_parse_player_response).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/innertube_request.proto. Tag 2 is the only field. */
data class UstreamerFlags(
    val send_video_playback_config: Boolean? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        send_video_playback_config?.let { w.writeTag(2, 0); w.writeBool(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is UstreamerFlags) return false
        return send_video_playback_config == other.send_video_playback_config && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + send_video_playback_config.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): UstreamerFlags {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_send_video_playback_config: Boolean? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    2 -> if (wt == 0) { f_send_video_playback_config = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return UstreamerFlags(send_video_playback_config = f_send_video_playback_config).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/onesie_innertube_request.proto - the plaintext payload carried (encrypted) inside InnertubeRequest. */
data class OnesieInnertubeRequest(
    val url: String? = null,
    val headers: List<HttpHeader> = emptyList(),
    val body: String? = null,
    val proxied_by_trusted_bandaid: Boolean? = null,
    val skip_response_encryption: Boolean? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        url?.let { w.writeTag(1, 2); w.writeString(it) }
        for (e in headers) { w.writeTag(2, 2); w.writeMessage(e.encode()) }
        body?.let { w.writeTag(3, 2); w.writeString(it) }
        proxied_by_trusted_bandaid?.let { w.writeTag(4, 0); w.writeBool(it) }
        skip_response_encryption?.let { w.writeTag(6, 0); w.writeBool(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is OnesieInnertubeRequest) return false
        return url == other.url && headers == other.headers && body == other.body && proxied_by_trusted_bandaid == other.proxied_by_trusted_bandaid && skip_response_encryption == other.skip_response_encryption && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + url.hashCode()
        result = 31 * result + headers.hashCode()
        result = 31 * result + body.hashCode()
        result = 31 * result + proxied_by_trusted_bandaid.hashCode()
        result = 31 * result + skip_response_encryption.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): OnesieInnertubeRequest {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_url: String? = null
            val f_headers = mutableListOf<HttpHeader>()
            var f_body: String? = null
            var f_proxied_by_trusted_bandaid: Boolean? = null
            var f_skip_response_encryption: Boolean? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_url = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_headers.add(HttpHeader.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_body = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_proxied_by_trusted_bandaid = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_skip_response_encryption = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return OnesieInnertubeRequest(url = f_url, headers = f_headers, body = f_body, proxied_by_trusted_bandaid = f_proxied_by_trusted_bandaid, skip_response_encryption = f_skip_response_encryption).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/onesie_header.proto. last_modified is UINT64 (adapter), expected_media_size_bytes is signed INT64. */
data class OnesieHeader(
    val type: OnesieHeaderType? = null,
    val video_id: String? = null,
    val itag: String? = null,
    val crypto_params: CryptoParams? = null,
    val last_modified: Long? = null,
    val expected_media_size_bytes: Long? = null,
    val restricted_formats: List<String> = emptyList(),
    val xtags: String? = null,
    val sequence_number: Long? = null,
    val field23: OnesieHeader.UnknownMessage1? = null,
    val field34: OnesieHeader.UnknownMessage2? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        type?.let { w.writeTag(1, 0); w.writeEnum(it) }
        video_id?.let { w.writeTag(2, 2); w.writeString(it) }
        itag?.let { w.writeTag(3, 2); w.writeString(it) }
        crypto_params?.let { w.writeTag(4, 2); w.writeMessage(it.encode()) }
        last_modified?.let { w.writeTag(5, 0); w.writeUInt64(it) }
        expected_media_size_bytes?.let { w.writeTag(7, 0); w.writeInt64(it) }
        for (e in restricted_formats) { w.writeTag(11, 2); w.writeString(e) }
        xtags?.let { w.writeTag(15, 2); w.writeString(it) }
        sequence_number?.let { w.writeTag(18, 0); w.writeInt64(it) }
        field23?.let { w.writeTag(23, 2); w.writeMessage(it.encode()) }
        field34?.let { w.writeTag(34, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is OnesieHeader) return false
        return type == other.type && video_id == other.video_id && itag == other.itag && crypto_params == other.crypto_params && last_modified == other.last_modified && expected_media_size_bytes == other.expected_media_size_bytes && restricted_formats == other.restricted_formats && xtags == other.xtags && sequence_number == other.sequence_number && field23 == other.field23 && field34 == other.field34 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + type.hashCode()
        result = 31 * result + video_id.hashCode()
        result = 31 * result + itag.hashCode()
        result = 31 * result + crypto_params.hashCode()
        result = 31 * result + last_modified.hashCode()
        result = 31 * result + expected_media_size_bytes.hashCode()
        result = 31 * result + restricted_formats.hashCode()
        result = 31 * result + xtags.hashCode()
        result = 31 * result + sequence_number.hashCode()
        result = 31 * result + field23.hashCode()
        result = 31 * result + field34.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** OnesieHeader.UnknownMessage1 in the original: tag 2 is the only field. */
    data class UnknownMessage1(
        val video_id: String? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            video_id?.let { w.writeTag(2, 2); w.writeString(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is OnesieHeader.UnknownMessage1) return false
            return video_id == other.video_id && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + video_id.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): OnesieHeader.UnknownMessage1 {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_video_id: String? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        2 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return UnknownMessage1(video_id = f_video_id).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    /** OnesieHeader.UnknownMessage2 in the original. */
    data class UnknownMessage2(
        val itag_denylist: List<String> = emptyList(),
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            for (e in itag_denylist) { w.writeTag(1, 2); w.writeString(e) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is OnesieHeader.UnknownMessage2) return false
            return itag_denylist == other.itag_denylist && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + itag_denylist.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): OnesieHeader.UnknownMessage2 {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                val f_itag_denylist = mutableListOf<String>()
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 2) { f_itag_denylist.add(r.readString()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return UnknownMessage2(itag_denylist = f_itag_denylist).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): OnesieHeader {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_type: OnesieHeaderType? = null
            var f_video_id: String? = null
            var f_itag: String? = null
            var f_crypto_params: CryptoParams? = null
            var f_last_modified: Long? = null
            var f_expected_media_size_bytes: Long? = null
            val f_restricted_formats = mutableListOf<String>()
            var f_xtags: String? = null
            var f_sequence_number: Long? = null
            var f_field23: OnesieHeader.UnknownMessage1? = null
            var f_field34: OnesieHeader.UnknownMessage2? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_type = run { val v = r.readVarint().toInt(); val e = OnesieHeaderType.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_itag = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_crypto_params = CryptoParams.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_last_modified = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    7 -> if (wt == 0) { f_expected_media_size_bytes = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    11 -> if (wt == 2) { f_restricted_formats.add(r.readString()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    15 -> if (wt == 2) { f_xtags = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    18 -> if (wt == 0) { f_sequence_number = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    23 -> if (wt == 2) { f_field23 = OnesieHeader.UnknownMessage1.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    34 -> if (wt == 2) { f_field34 = OnesieHeader.UnknownMessage2.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return OnesieHeader(type = f_type, video_id = f_video_id, itag = f_itag, crypto_params = f_crypto_params, last_modified = f_last_modified, expected_media_size_bytes = f_expected_media_size_bytes, restricted_formats = f_restricted_formats, xtags = f_xtags, sequence_number = f_sequence_number, field23 = f_field23, field34 = f_field34).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/crypto_params.proto. Nested enum CompressionType (VAL_0/VAL_1/VAL_2, names already lost at source) lives in SabrEnums.kt. */
data class CryptoParams(
    val hmac: ByteArray? = null,
    val iv: ByteArray? = null,
    val compression_type: CryptoParamsCompressionType? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        hmac?.let { w.writeTag(4, 2); w.writeBytes(it) }
        iv?.let { w.writeTag(5, 2); w.writeBytes(it) }
        compression_type?.let { w.writeTag(6, 0); w.writeEnum(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is CryptoParams) return false
        return WireCodec.bytesEquals(hmac, other.hmac) && WireCodec.bytesEquals(iv, other.iv) && compression_type == other.compression_type && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + WireCodec.bytesHash(hmac)
        result = 31 * result + WireCodec.bytesHash(iv)
        result = 31 * result + compression_type.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): CryptoParams {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_hmac: ByteArray? = null
            var f_iv: ByteArray? = null
            var f_compression_type: CryptoParamsCompressionType? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    4 -> if (wt == 2) { f_hmac = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_iv = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 0) { f_compression_type = run { val v = r.readVarint().toInt(); val e = CryptoParamsCompressionType.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return CryptoParams(hmac = f_hmac, iv = f_iv, compression_type = f_compression_type).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/onesie_innertube_response.proto. */
data class OnesieInnertubeResponse(
    val onesie_proxy_status: OnesieProxyStatus? = null,
    val http_status: Int? = null,
    val headers: List<HttpHeader> = emptyList(),
    val body: ByteArray? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        onesie_proxy_status?.let { w.writeTag(1, 0); w.writeEnum(it) }
        http_status?.let { w.writeTag(2, 0); w.writeInt32(it) }
        for (e in headers) { w.writeTag(3, 2); w.writeMessage(e.encode()) }
        body?.let { w.writeTag(4, 2); w.writeBytes(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is OnesieInnertubeResponse) return false
        return onesie_proxy_status == other.onesie_proxy_status && http_status == other.http_status && headers == other.headers && WireCodec.bytesEquals(body, other.body) && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + onesie_proxy_status.hashCode()
        result = 31 * result + http_status.hashCode()
        result = 31 * result + headers.hashCode()
        result = 31 * result + WireCodec.bytesHash(body)
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): OnesieInnertubeResponse {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_onesie_proxy_status: OnesieProxyStatus? = null
            var f_http_status: Int? = null
            val f_headers = mutableListOf<HttpHeader>()
            var f_body: ByteArray? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_onesie_proxy_status = run { val v = r.readVarint().toInt(); val e = OnesieProxyStatus.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_http_status = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_headers.add(HttpHeader.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_body = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return OnesieInnertubeResponse(onesie_proxy_status = f_onesie_proxy_status, http_status = f_http_status, headers = f_headers, body = f_body).apply { unknownFields = unk.toByteArray() }
        }
    }
}
