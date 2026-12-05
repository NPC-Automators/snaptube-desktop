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


/** video_streaming/video_playback_abr_request.proto - the SABR request body sent by UmpRequestHelper. */
data class VideoPlaybackAbrRequest(
    val client_abr_state: ClientAbrState? = null,
    val selected_format_ids: List<FormatId> = emptyList(),
    val buffered_ranges: List<BufferedRange> = emptyList(),
    val video_playback_ustreamer_config: ByteArray? = null,
    val lo: Lo? = null,
    val selected_audio_format_ids: List<FormatId> = emptyList(),
    val selected_video_format_ids: List<FormatId> = emptyList(),
    val streamer_context: StreamerContext? = null,
    val field21: OQa? = null,
    val field22: Int? = null,
    val field23: Int? = null,
    val field1000: List<Pqa> = emptyList(),
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        client_abr_state?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        for (e in selected_format_ids) { w.writeTag(2, 2); w.writeMessage(e.encode()) }
        for (e in buffered_ranges) { w.writeTag(3, 2); w.writeMessage(e.encode()) }
        video_playback_ustreamer_config?.let { w.writeTag(5, 2); w.writeBytes(it) }
        lo?.let { w.writeTag(6, 2); w.writeMessage(it.encode()) }
        for (e in selected_audio_format_ids) { w.writeTag(16, 2); w.writeMessage(e.encode()) }
        for (e in selected_video_format_ids) { w.writeTag(17, 2); w.writeMessage(e.encode()) }
        streamer_context?.let { w.writeTag(19, 2); w.writeMessage(it.encode()) }
        field21?.let { w.writeTag(21, 2); w.writeMessage(it.encode()) }
        field22?.let { w.writeTag(22, 0); w.writeInt32(it) }
        field23?.let { w.writeTag(23, 0); w.writeInt32(it) }
        for (e in field1000) { w.writeTag(1000, 2); w.writeMessage(e.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is VideoPlaybackAbrRequest) return false
        return client_abr_state == other.client_abr_state && selected_format_ids == other.selected_format_ids && buffered_ranges == other.buffered_ranges && WireCodec.bytesEquals(video_playback_ustreamer_config, other.video_playback_ustreamer_config) && lo == other.lo && selected_audio_format_ids == other.selected_audio_format_ids && selected_video_format_ids == other.selected_video_format_ids && streamer_context == other.streamer_context && field21 == other.field21 && field22 == other.field22 && field23 == other.field23 && field1000 == other.field1000 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + client_abr_state.hashCode()
        result = 31 * result + selected_format_ids.hashCode()
        result = 31 * result + buffered_ranges.hashCode()
        result = 31 * result + WireCodec.bytesHash(video_playback_ustreamer_config)
        result = 31 * result + lo.hashCode()
        result = 31 * result + selected_audio_format_ids.hashCode()
        result = 31 * result + selected_video_format_ids.hashCode()
        result = 31 * result + streamer_context.hashCode()
        result = 31 * result + field21.hashCode()
        result = 31 * result + field22.hashCode()
        result = 31 * result + field23.hashCode()
        result = 31 * result + field1000.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): VideoPlaybackAbrRequest {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_client_abr_state: ClientAbrState? = null
            val f_selected_format_ids = mutableListOf<FormatId>()
            val f_buffered_ranges = mutableListOf<BufferedRange>()
            var f_video_playback_ustreamer_config: ByteArray? = null
            var f_lo: Lo? = null
            val f_selected_audio_format_ids = mutableListOf<FormatId>()
            val f_selected_video_format_ids = mutableListOf<FormatId>()
            var f_streamer_context: StreamerContext? = null
            var f_field21: OQa? = null
            var f_field22: Int? = null
            var f_field23: Int? = null
            val f_field1000 = mutableListOf<Pqa>()
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_client_abr_state = ClientAbrState.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_selected_format_ids.add(FormatId.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_buffered_ranges.add(BufferedRange.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_video_playback_ustreamer_config = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_lo = Lo.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    16 -> if (wt == 2) { f_selected_audio_format_ids.add(FormatId.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    17 -> if (wt == 2) { f_selected_video_format_ids.add(FormatId.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    19 -> if (wt == 2) { f_streamer_context = StreamerContext.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    21 -> if (wt == 2) { f_field21 = OQa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    22 -> if (wt == 0) { f_field22 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    23 -> if (wt == 0) { f_field23 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    1000 -> if (wt == 2) { f_field1000.add(Pqa.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return VideoPlaybackAbrRequest(client_abr_state = f_client_abr_state, selected_format_ids = f_selected_format_ids, buffered_ranges = f_buffered_ranges, video_playback_ustreamer_config = f_video_playback_ustreamer_config, lo = f_lo, selected_audio_format_ids = f_selected_audio_format_ids, selected_video_format_ids = f_selected_video_format_ids, streamer_context = f_streamer_context, field21 = f_field21, field22 = f_field22, field23 = f_field23, field1000 = f_field1000).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/client_abr_state.proto - largest request leaf (46 fields). Only SINT32 in the whole schema: last_manual_direction (tag 14). Nested enum EnabledTrackTypes lives in SabrEnums.kt. */
data class ClientAbrState(
    val time_since_last_manual_format_selection_ms: Long? = null,
    val last_manual_direction: Int? = null,
    val last_manual_selected_resolution: Int? = null,
    val detailed_network_type: Int? = null,
    val client_viewport_width: Int? = null,
    val client_viewport_height: Int? = null,
    val client_bitrate_cap_bytes_per_sec: Long? = null,
    val sticky_resolution: Int? = null,
    val client_viewport_is_flexible: Boolean? = null,
    val bandwidth_estimate: Long? = null,
    val min_audio_quality: AudioQuality? = null,
    val max_audio_quality: AudioQuality? = null,
    val video_quality_setting: VideoQualitySetting? = null,
    val audio_route: PlaybackAudioRouteOutputType? = null,
    val player_time_ms: Long? = null,
    val time_since_last_seek: Long? = null,
    val data_saver_mode: Boolean? = null,
    val network_metered_state: NetworkMeteredState? = null,
    val visibility: Int? = null,
    val playback_rate: Float? = null,
    val elapsed_wall_time_ms: Long? = null,
    val media_capabilities: MediaCapabilities? = null,
    val time_since_last_action_ms: Long? = null,
    val enabled_track_types_bitfield: Int? = null,
    val max_pacing_rate: Int? = null,
    val player_state: Long? = null,
    val drc_enabled: Boolean? = null,
    val field48: Int? = null,
    val field50: Int? = null,
    val field51: Int? = null,
    val sabr_report_request_cancellation_info: Int? = null,
    val disable_streaming_xhr: Boolean? = null,
    val field57: Long? = null,
    val prefer_vp9: Boolean? = null,
    val av1_quality_threshold: Int? = null,
    val field60: Int? = null,
    val is_prefetch: Boolean? = null,
    val sabr_support_quality_constraints: Boolean? = null,
    val sabr_license_constraint: ByteArray? = null,
    val allow_proxima_live_latency: Int? = null,
    val sabr_force_proxima: Int? = null,
    val field67: Int? = null,
    val sabr_force_max_network_interruption_duration_ms: Long? = null,
    val audio_track_id: String? = null,
    val enable_voice_boost: Boolean? = null,
    val playback_authorization: PlaybackAuthorization? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        time_since_last_manual_format_selection_ms?.let { w.writeTag(13, 0); w.writeInt64(it) }
        last_manual_direction?.let { w.writeTag(14, 0); w.writeSInt32(it) }
        last_manual_selected_resolution?.let { w.writeTag(16, 0); w.writeInt32(it) }
        detailed_network_type?.let { w.writeTag(17, 0); w.writeInt32(it) }
        client_viewport_width?.let { w.writeTag(18, 0); w.writeInt32(it) }
        client_viewport_height?.let { w.writeTag(19, 0); w.writeInt32(it) }
        client_bitrate_cap_bytes_per_sec?.let { w.writeTag(20, 0); w.writeInt64(it) }
        sticky_resolution?.let { w.writeTag(21, 0); w.writeInt32(it) }
        client_viewport_is_flexible?.let { w.writeTag(22, 0); w.writeBool(it) }
        bandwidth_estimate?.let { w.writeTag(23, 0); w.writeInt64(it) }
        min_audio_quality?.let { w.writeTag(24, 0); w.writeEnum(it) }
        max_audio_quality?.let { w.writeTag(25, 0); w.writeEnum(it) }
        video_quality_setting?.let { w.writeTag(26, 0); w.writeEnum(it) }
        audio_route?.let { w.writeTag(27, 0); w.writeEnum(it) }
        player_time_ms?.let { w.writeTag(28, 0); w.writeInt64(it) }
        time_since_last_seek?.let { w.writeTag(29, 0); w.writeInt64(it) }
        data_saver_mode?.let { w.writeTag(30, 0); w.writeBool(it) }
        network_metered_state?.let { w.writeTag(32, 0); w.writeEnum(it) }
        visibility?.let { w.writeTag(34, 0); w.writeInt32(it) }
        playback_rate?.let { w.writeTag(35, 5); w.writeFloat(it) }
        elapsed_wall_time_ms?.let { w.writeTag(36, 0); w.writeInt64(it) }
        media_capabilities?.let { w.writeTag(38, 2); w.writeMessage(it.encode()) }
        time_since_last_action_ms?.let { w.writeTag(39, 0); w.writeInt64(it) }
        enabled_track_types_bitfield?.let { w.writeTag(40, 0); w.writeInt32(it) }
        max_pacing_rate?.let { w.writeTag(43, 0); w.writeInt32(it) }
        player_state?.let { w.writeTag(44, 0); w.writeInt64(it) }
        drc_enabled?.let { w.writeTag(46, 0); w.writeBool(it) }
        field48?.let { w.writeTag(48, 0); w.writeInt32(it) }
        field50?.let { w.writeTag(50, 0); w.writeInt32(it) }
        field51?.let { w.writeTag(51, 0); w.writeInt32(it) }
        sabr_report_request_cancellation_info?.let { w.writeTag(54, 0); w.writeInt32(it) }
        disable_streaming_xhr?.let { w.writeTag(56, 0); w.writeBool(it) }
        field57?.let { w.writeTag(57, 0); w.writeInt64(it) }
        prefer_vp9?.let { w.writeTag(58, 0); w.writeBool(it) }
        av1_quality_threshold?.let { w.writeTag(59, 0); w.writeInt32(it) }
        field60?.let { w.writeTag(60, 0); w.writeInt32(it) }
        is_prefetch?.let { w.writeTag(61, 0); w.writeBool(it) }
        sabr_support_quality_constraints?.let { w.writeTag(62, 0); w.writeBool(it) }
        sabr_license_constraint?.let { w.writeTag(63, 2); w.writeBytes(it) }
        allow_proxima_live_latency?.let { w.writeTag(64, 0); w.writeInt32(it) }
        sabr_force_proxima?.let { w.writeTag(66, 0); w.writeInt32(it) }
        field67?.let { w.writeTag(67, 0); w.writeInt32(it) }
        sabr_force_max_network_interruption_duration_ms?.let { w.writeTag(68, 0); w.writeInt64(it) }
        audio_track_id?.let { w.writeTag(69, 2); w.writeString(it) }
        enable_voice_boost?.let { w.writeTag(76, 0); w.writeBool(it) }
        playback_authorization?.let { w.writeTag(79, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ClientAbrState) return false
        return time_since_last_manual_format_selection_ms == other.time_since_last_manual_format_selection_ms && last_manual_direction == other.last_manual_direction && last_manual_selected_resolution == other.last_manual_selected_resolution && detailed_network_type == other.detailed_network_type && client_viewport_width == other.client_viewport_width && client_viewport_height == other.client_viewport_height && client_bitrate_cap_bytes_per_sec == other.client_bitrate_cap_bytes_per_sec && sticky_resolution == other.sticky_resolution && client_viewport_is_flexible == other.client_viewport_is_flexible && bandwidth_estimate == other.bandwidth_estimate && min_audio_quality == other.min_audio_quality && max_audio_quality == other.max_audio_quality && video_quality_setting == other.video_quality_setting && audio_route == other.audio_route && player_time_ms == other.player_time_ms && time_since_last_seek == other.time_since_last_seek && data_saver_mode == other.data_saver_mode && network_metered_state == other.network_metered_state && visibility == other.visibility && playback_rate == other.playback_rate && elapsed_wall_time_ms == other.elapsed_wall_time_ms && media_capabilities == other.media_capabilities && time_since_last_action_ms == other.time_since_last_action_ms && enabled_track_types_bitfield == other.enabled_track_types_bitfield && max_pacing_rate == other.max_pacing_rate && player_state == other.player_state && drc_enabled == other.drc_enabled && field48 == other.field48 && field50 == other.field50 && field51 == other.field51 && sabr_report_request_cancellation_info == other.sabr_report_request_cancellation_info && disable_streaming_xhr == other.disable_streaming_xhr && field57 == other.field57 && prefer_vp9 == other.prefer_vp9 && av1_quality_threshold == other.av1_quality_threshold && field60 == other.field60 && is_prefetch == other.is_prefetch && sabr_support_quality_constraints == other.sabr_support_quality_constraints && WireCodec.bytesEquals(sabr_license_constraint, other.sabr_license_constraint) && allow_proxima_live_latency == other.allow_proxima_live_latency && sabr_force_proxima == other.sabr_force_proxima && field67 == other.field67 && sabr_force_max_network_interruption_duration_ms == other.sabr_force_max_network_interruption_duration_ms && audio_track_id == other.audio_track_id && enable_voice_boost == other.enable_voice_boost && playback_authorization == other.playback_authorization && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + time_since_last_manual_format_selection_ms.hashCode()
        result = 31 * result + last_manual_direction.hashCode()
        result = 31 * result + last_manual_selected_resolution.hashCode()
        result = 31 * result + detailed_network_type.hashCode()
        result = 31 * result + client_viewport_width.hashCode()
        result = 31 * result + client_viewport_height.hashCode()
        result = 31 * result + client_bitrate_cap_bytes_per_sec.hashCode()
        result = 31 * result + sticky_resolution.hashCode()
        result = 31 * result + client_viewport_is_flexible.hashCode()
        result = 31 * result + bandwidth_estimate.hashCode()
        result = 31 * result + min_audio_quality.hashCode()
        result = 31 * result + max_audio_quality.hashCode()
        result = 31 * result + video_quality_setting.hashCode()
        result = 31 * result + audio_route.hashCode()
        result = 31 * result + player_time_ms.hashCode()
        result = 31 * result + time_since_last_seek.hashCode()
        result = 31 * result + data_saver_mode.hashCode()
        result = 31 * result + network_metered_state.hashCode()
        result = 31 * result + visibility.hashCode()
        result = 31 * result + playback_rate.hashCode()
        result = 31 * result + elapsed_wall_time_ms.hashCode()
        result = 31 * result + media_capabilities.hashCode()
        result = 31 * result + time_since_last_action_ms.hashCode()
        result = 31 * result + enabled_track_types_bitfield.hashCode()
        result = 31 * result + max_pacing_rate.hashCode()
        result = 31 * result + player_state.hashCode()
        result = 31 * result + drc_enabled.hashCode()
        result = 31 * result + field48.hashCode()
        result = 31 * result + field50.hashCode()
        result = 31 * result + field51.hashCode()
        result = 31 * result + sabr_report_request_cancellation_info.hashCode()
        result = 31 * result + disable_streaming_xhr.hashCode()
        result = 31 * result + field57.hashCode()
        result = 31 * result + prefer_vp9.hashCode()
        result = 31 * result + av1_quality_threshold.hashCode()
        result = 31 * result + field60.hashCode()
        result = 31 * result + is_prefetch.hashCode()
        result = 31 * result + sabr_support_quality_constraints.hashCode()
        result = 31 * result + WireCodec.bytesHash(sabr_license_constraint)
        result = 31 * result + allow_proxima_live_latency.hashCode()
        result = 31 * result + sabr_force_proxima.hashCode()
        result = 31 * result + field67.hashCode()
        result = 31 * result + sabr_force_max_network_interruption_duration_ms.hashCode()
        result = 31 * result + audio_track_id.hashCode()
        result = 31 * result + enable_voice_boost.hashCode()
        result = 31 * result + playback_authorization.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): ClientAbrState {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_time_since_last_manual_format_selection_ms: Long? = null
            var f_last_manual_direction: Int? = null
            var f_last_manual_selected_resolution: Int? = null
            var f_detailed_network_type: Int? = null
            var f_client_viewport_width: Int? = null
            var f_client_viewport_height: Int? = null
            var f_client_bitrate_cap_bytes_per_sec: Long? = null
            var f_sticky_resolution: Int? = null
            var f_client_viewport_is_flexible: Boolean? = null
            var f_bandwidth_estimate: Long? = null
            var f_min_audio_quality: AudioQuality? = null
            var f_max_audio_quality: AudioQuality? = null
            var f_video_quality_setting: VideoQualitySetting? = null
            var f_audio_route: PlaybackAudioRouteOutputType? = null
            var f_player_time_ms: Long? = null
            var f_time_since_last_seek: Long? = null
            var f_data_saver_mode: Boolean? = null
            var f_network_metered_state: NetworkMeteredState? = null
            var f_visibility: Int? = null
            var f_playback_rate: Float? = null
            var f_elapsed_wall_time_ms: Long? = null
            var f_media_capabilities: MediaCapabilities? = null
            var f_time_since_last_action_ms: Long? = null
            var f_enabled_track_types_bitfield: Int? = null
            var f_max_pacing_rate: Int? = null
            var f_player_state: Long? = null
            var f_drc_enabled: Boolean? = null
            var f_field48: Int? = null
            var f_field50: Int? = null
            var f_field51: Int? = null
            var f_sabr_report_request_cancellation_info: Int? = null
            var f_disable_streaming_xhr: Boolean? = null
            var f_field57: Long? = null
            var f_prefer_vp9: Boolean? = null
            var f_av1_quality_threshold: Int? = null
            var f_field60: Int? = null
            var f_is_prefetch: Boolean? = null
            var f_sabr_support_quality_constraints: Boolean? = null
            var f_sabr_license_constraint: ByteArray? = null
            var f_allow_proxima_live_latency: Int? = null
            var f_sabr_force_proxima: Int? = null
            var f_field67: Int? = null
            var f_sabr_force_max_network_interruption_duration_ms: Long? = null
            var f_audio_track_id: String? = null
            var f_enable_voice_boost: Boolean? = null
            var f_playback_authorization: PlaybackAuthorization? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    13 -> if (wt == 0) { f_time_since_last_manual_format_selection_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    14 -> if (wt == 0) { f_last_manual_direction = WireCodec.zigzagDecode32(r.readVarint()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    16 -> if (wt == 0) { f_last_manual_selected_resolution = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    17 -> if (wt == 0) { f_detailed_network_type = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    18 -> if (wt == 0) { f_client_viewport_width = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    19 -> if (wt == 0) { f_client_viewport_height = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    20 -> if (wt == 0) { f_client_bitrate_cap_bytes_per_sec = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    21 -> if (wt == 0) { f_sticky_resolution = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    22 -> if (wt == 0) { f_client_viewport_is_flexible = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    23 -> if (wt == 0) { f_bandwidth_estimate = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    24 -> if (wt == 0) { f_min_audio_quality = run { val v = r.readVarint().toInt(); val e = AudioQuality.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    25 -> if (wt == 0) { f_max_audio_quality = run { val v = r.readVarint().toInt(); val e = AudioQuality.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    26 -> if (wt == 0) { f_video_quality_setting = run { val v = r.readVarint().toInt(); val e = VideoQualitySetting.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    27 -> if (wt == 0) { f_audio_route = run { val v = r.readVarint().toInt(); val e = PlaybackAudioRouteOutputType.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    28 -> if (wt == 0) { f_player_time_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    29 -> if (wt == 0) { f_time_since_last_seek = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    30 -> if (wt == 0) { f_data_saver_mode = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    32 -> if (wt == 0) { f_network_metered_state = run { val v = r.readVarint().toInt(); val e = NetworkMeteredState.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    34 -> if (wt == 0) { f_visibility = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    35 -> if (wt == 5) { f_playback_rate = r.readFloat() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    36 -> if (wt == 0) { f_elapsed_wall_time_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    38 -> if (wt == 2) { f_media_capabilities = MediaCapabilities.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    39 -> if (wt == 0) { f_time_since_last_action_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    40 -> if (wt == 0) { f_enabled_track_types_bitfield = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    43 -> if (wt == 0) { f_max_pacing_rate = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    44 -> if (wt == 0) { f_player_state = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    46 -> if (wt == 0) { f_drc_enabled = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    48 -> if (wt == 0) { f_field48 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    50 -> if (wt == 0) { f_field50 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    51 -> if (wt == 0) { f_field51 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    54 -> if (wt == 0) { f_sabr_report_request_cancellation_info = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    56 -> if (wt == 0) { f_disable_streaming_xhr = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    57 -> if (wt == 0) { f_field57 = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    58 -> if (wt == 0) { f_prefer_vp9 = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    59 -> if (wt == 0) { f_av1_quality_threshold = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    60 -> if (wt == 0) { f_field60 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    61 -> if (wt == 0) { f_is_prefetch = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    62 -> if (wt == 0) { f_sabr_support_quality_constraints = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    63 -> if (wt == 2) { f_sabr_license_constraint = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    64 -> if (wt == 0) { f_allow_proxima_live_latency = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    66 -> if (wt == 0) { f_sabr_force_proxima = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    67 -> if (wt == 0) { f_field67 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    68 -> if (wt == 0) { f_sabr_force_max_network_interruption_duration_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    69 -> if (wt == 2) { f_audio_track_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    76 -> if (wt == 0) { f_enable_voice_boost = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    79 -> if (wt == 2) { f_playback_authorization = PlaybackAuthorization.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return ClientAbrState(time_since_last_manual_format_selection_ms = f_time_since_last_manual_format_selection_ms, last_manual_direction = f_last_manual_direction, last_manual_selected_resolution = f_last_manual_selected_resolution, detailed_network_type = f_detailed_network_type, client_viewport_width = f_client_viewport_width, client_viewport_height = f_client_viewport_height, client_bitrate_cap_bytes_per_sec = f_client_bitrate_cap_bytes_per_sec, sticky_resolution = f_sticky_resolution, client_viewport_is_flexible = f_client_viewport_is_flexible, bandwidth_estimate = f_bandwidth_estimate, min_audio_quality = f_min_audio_quality, max_audio_quality = f_max_audio_quality, video_quality_setting = f_video_quality_setting, audio_route = f_audio_route, player_time_ms = f_player_time_ms, time_since_last_seek = f_time_since_last_seek, data_saver_mode = f_data_saver_mode, network_metered_state = f_network_metered_state, visibility = f_visibility, playback_rate = f_playback_rate, elapsed_wall_time_ms = f_elapsed_wall_time_ms, media_capabilities = f_media_capabilities, time_since_last_action_ms = f_time_since_last_action_ms, enabled_track_types_bitfield = f_enabled_track_types_bitfield, max_pacing_rate = f_max_pacing_rate, player_state = f_player_state, drc_enabled = f_drc_enabled, field48 = f_field48, field50 = f_field50, field51 = f_field51, sabr_report_request_cancellation_info = f_sabr_report_request_cancellation_info, disable_streaming_xhr = f_disable_streaming_xhr, field57 = f_field57, prefer_vp9 = f_prefer_vp9, av1_quality_threshold = f_av1_quality_threshold, field60 = f_field60, is_prefetch = f_is_prefetch, sabr_support_quality_constraints = f_sabr_support_quality_constraints, sabr_license_constraint = f_sabr_license_constraint, allow_proxima_live_latency = f_allow_proxima_live_latency, sabr_force_proxima = f_sabr_force_proxima, field67 = f_field67, sabr_force_max_network_interruption_duration_ms = f_sabr_force_max_network_interruption_duration_ms, audio_track_id = f_audio_track_id, enable_voice_boost = f_enable_voice_boost, playback_authorization = f_playback_authorization).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/streamer_context.proto. unsent_sabr_contexts (tag 6) is a repeated INT32: the adapter encodes it unpacked (ProtoAdapter.INT32.asRepeated()); the decoder here accepts BOTH unpacked and packed forms. */
data class StreamerContext(
    val client_info: StreamerContext.ClientInfo? = null,
    val po_token: ByteArray? = null,
    val playback_cookie: ByteArray? = null,
    val gp: ByteArray? = null,
    val sabr_contexts: List<StreamerContext.SabrContext> = emptyList(),
    val unsent_sabr_contexts: List<Int> = emptyList(),
    val field7: String? = null,
    val field8: StreamerContext.Gqa? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        client_info?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        po_token?.let { w.writeTag(2, 2); w.writeBytes(it) }
        playback_cookie?.let { w.writeTag(3, 2); w.writeBytes(it) }
        gp?.let { w.writeTag(4, 2); w.writeBytes(it) }
        for (e in sabr_contexts) { w.writeTag(5, 2); w.writeMessage(e.encode()) }
        for (e in unsent_sabr_contexts) { w.writeTag(6, 0); w.writeInt32(e) }
        field7?.let { w.writeTag(7, 2); w.writeString(it) }
        field8?.let { w.writeTag(8, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is StreamerContext) return false
        return client_info == other.client_info && WireCodec.bytesEquals(po_token, other.po_token) && WireCodec.bytesEquals(playback_cookie, other.playback_cookie) && WireCodec.bytesEquals(gp, other.gp) && sabr_contexts == other.sabr_contexts && unsent_sabr_contexts == other.unsent_sabr_contexts && field7 == other.field7 && field8 == other.field8 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + client_info.hashCode()
        result = 31 * result + WireCodec.bytesHash(po_token)
        result = 31 * result + WireCodec.bytesHash(playback_cookie)
        result = 31 * result + WireCodec.bytesHash(gp)
        result = 31 * result + sabr_contexts.hashCode()
        result = 31 * result + unsent_sabr_contexts.hashCode()
        result = 31 * result + field7.hashCode()
        result = 31 * result + field8.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** StreamerContext.ClientInfo in the original. */
    data class ClientInfo(
        val device_make: String? = null,
        val device_model: String? = null,
        val client_name: Int? = null,
        val client_version: String? = null,
        val os_name: String? = null,
        val os_version: String? = null,
        val accept_language: String? = null,
        val accept_region: String? = null,
        val screen_width_points: Int? = null,
        val screen_height_points: Int? = null,
        val screen_width_inches: Float? = null,
        val screen_height_inches: Float? = null,
        val screen_pixel_density: Int? = null,
        val client_form_factor: ClientFormFactor? = null,
        val gmscore_version_code: Int? = null,
        val window_width_points: Int? = null,
        val window_height_points: Int? = null,
        val android_sdk_version: Int? = null,
        val screen_density_float: Float? = null,
        val utc_offset_minutes: Long? = null,
        val time_zone: String? = null,
        val chipset: String? = null,
        val gl_device_info: StreamerContext.GLDeviceInfo? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            device_make?.let { w.writeTag(12, 2); w.writeString(it) }
            device_model?.let { w.writeTag(13, 2); w.writeString(it) }
            client_name?.let { w.writeTag(16, 0); w.writeInt32(it) }
            client_version?.let { w.writeTag(17, 2); w.writeString(it) }
            os_name?.let { w.writeTag(18, 2); w.writeString(it) }
            os_version?.let { w.writeTag(19, 2); w.writeString(it) }
            accept_language?.let { w.writeTag(21, 2); w.writeString(it) }
            accept_region?.let { w.writeTag(22, 2); w.writeString(it) }
            screen_width_points?.let { w.writeTag(37, 0); w.writeInt32(it) }
            screen_height_points?.let { w.writeTag(38, 0); w.writeInt32(it) }
            screen_width_inches?.let { w.writeTag(39, 5); w.writeFloat(it) }
            screen_height_inches?.let { w.writeTag(40, 5); w.writeFloat(it) }
            screen_pixel_density?.let { w.writeTag(41, 0); w.writeInt32(it) }
            client_form_factor?.let { w.writeTag(46, 0); w.writeEnum(it) }
            gmscore_version_code?.let { w.writeTag(50, 0); w.writeInt32(it) }
            window_width_points?.let { w.writeTag(55, 0); w.writeInt32(it) }
            window_height_points?.let { w.writeTag(56, 0); w.writeInt32(it) }
            android_sdk_version?.let { w.writeTag(64, 0); w.writeInt32(it) }
            screen_density_float?.let { w.writeTag(65, 5); w.writeFloat(it) }
            utc_offset_minutes?.let { w.writeTag(67, 0); w.writeInt64(it) }
            time_zone?.let { w.writeTag(80, 2); w.writeString(it) }
            chipset?.let { w.writeTag(92, 2); w.writeString(it) }
            gl_device_info?.let { w.writeTag(102, 2); w.writeMessage(it.encode()) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is StreamerContext.ClientInfo) return false
            return device_make == other.device_make && device_model == other.device_model && client_name == other.client_name && client_version == other.client_version && os_name == other.os_name && os_version == other.os_version && accept_language == other.accept_language && accept_region == other.accept_region && screen_width_points == other.screen_width_points && screen_height_points == other.screen_height_points && screen_width_inches == other.screen_width_inches && screen_height_inches == other.screen_height_inches && screen_pixel_density == other.screen_pixel_density && client_form_factor == other.client_form_factor && gmscore_version_code == other.gmscore_version_code && window_width_points == other.window_width_points && window_height_points == other.window_height_points && android_sdk_version == other.android_sdk_version && screen_density_float == other.screen_density_float && utc_offset_minutes == other.utc_offset_minutes && time_zone == other.time_zone && chipset == other.chipset && gl_device_info == other.gl_device_info && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + device_make.hashCode()
            result = 31 * result + device_model.hashCode()
            result = 31 * result + client_name.hashCode()
            result = 31 * result + client_version.hashCode()
            result = 31 * result + os_name.hashCode()
            result = 31 * result + os_version.hashCode()
            result = 31 * result + accept_language.hashCode()
            result = 31 * result + accept_region.hashCode()
            result = 31 * result + screen_width_points.hashCode()
            result = 31 * result + screen_height_points.hashCode()
            result = 31 * result + screen_width_inches.hashCode()
            result = 31 * result + screen_height_inches.hashCode()
            result = 31 * result + screen_pixel_density.hashCode()
            result = 31 * result + client_form_factor.hashCode()
            result = 31 * result + gmscore_version_code.hashCode()
            result = 31 * result + window_width_points.hashCode()
            result = 31 * result + window_height_points.hashCode()
            result = 31 * result + android_sdk_version.hashCode()
            result = 31 * result + screen_density_float.hashCode()
            result = 31 * result + utc_offset_minutes.hashCode()
            result = 31 * result + time_zone.hashCode()
            result = 31 * result + chipset.hashCode()
            result = 31 * result + gl_device_info.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): StreamerContext.ClientInfo {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_device_make: String? = null
                var f_device_model: String? = null
                var f_client_name: Int? = null
                var f_client_version: String? = null
                var f_os_name: String? = null
                var f_os_version: String? = null
                var f_accept_language: String? = null
                var f_accept_region: String? = null
                var f_screen_width_points: Int? = null
                var f_screen_height_points: Int? = null
                var f_screen_width_inches: Float? = null
                var f_screen_height_inches: Float? = null
                var f_screen_pixel_density: Int? = null
                var f_client_form_factor: ClientFormFactor? = null
                var f_gmscore_version_code: Int? = null
                var f_window_width_points: Int? = null
                var f_window_height_points: Int? = null
                var f_android_sdk_version: Int? = null
                var f_screen_density_float: Float? = null
                var f_utc_offset_minutes: Long? = null
                var f_time_zone: String? = null
                var f_chipset: String? = null
                var f_gl_device_info: StreamerContext.GLDeviceInfo? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        12 -> if (wt == 2) { f_device_make = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        13 -> if (wt == 2) { f_device_model = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        16 -> if (wt == 0) { f_client_name = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        17 -> if (wt == 2) { f_client_version = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        18 -> if (wt == 2) { f_os_name = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        19 -> if (wt == 2) { f_os_version = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        21 -> if (wt == 2) { f_accept_language = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        22 -> if (wt == 2) { f_accept_region = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        37 -> if (wt == 0) { f_screen_width_points = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        38 -> if (wt == 0) { f_screen_height_points = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        39 -> if (wt == 5) { f_screen_width_inches = r.readFloat() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        40 -> if (wt == 5) { f_screen_height_inches = r.readFloat() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        41 -> if (wt == 0) { f_screen_pixel_density = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        46 -> if (wt == 0) { f_client_form_factor = run { val v = r.readVarint().toInt(); val e = ClientFormFactor.fromValue(v); if (e != null) e else { unk.write(bytes, start, r.pos - start); null } } } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        50 -> if (wt == 0) { f_gmscore_version_code = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        55 -> if (wt == 0) { f_window_width_points = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        56 -> if (wt == 0) { f_window_height_points = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        64 -> if (wt == 0) { f_android_sdk_version = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        65 -> if (wt == 5) { f_screen_density_float = r.readFloat() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        67 -> if (wt == 0) { f_utc_offset_minutes = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        80 -> if (wt == 2) { f_time_zone = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        92 -> if (wt == 2) { f_chipset = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        102 -> if (wt == 2) { f_gl_device_info = StreamerContext.GLDeviceInfo.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return ClientInfo(device_make = f_device_make, device_model = f_device_model, client_name = f_client_name, client_version = f_client_version, os_name = f_os_name, os_version = f_os_version, accept_language = f_accept_language, accept_region = f_accept_region, screen_width_points = f_screen_width_points, screen_height_points = f_screen_height_points, screen_width_inches = f_screen_width_inches, screen_height_inches = f_screen_height_inches, screen_pixel_density = f_screen_pixel_density, client_form_factor = f_client_form_factor, gmscore_version_code = f_gmscore_version_code, window_width_points = f_window_width_points, window_height_points = f_window_height_points, android_sdk_version = f_android_sdk_version, screen_density_float = f_screen_density_float, utc_offset_minutes = f_utc_offset_minutes, time_zone = f_time_zone, chipset = f_chipset, gl_device_info = f_gl_device_info).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    /** StreamerContext.GLDeviceInfo in the original. */
    data class GLDeviceInfo(
        val gl_renderer: String? = null,
        val gl_es_version_major: Int? = null,
        val gl_es_version_minor: Int? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            gl_renderer?.let { w.writeTag(1, 2); w.writeString(it) }
            gl_es_version_major?.let { w.writeTag(2, 0); w.writeInt32(it) }
            gl_es_version_minor?.let { w.writeTag(3, 0); w.writeInt32(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is StreamerContext.GLDeviceInfo) return false
            return gl_renderer == other.gl_renderer && gl_es_version_major == other.gl_es_version_major && gl_es_version_minor == other.gl_es_version_minor && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + gl_renderer.hashCode()
            result = 31 * result + gl_es_version_major.hashCode()
            result = 31 * result + gl_es_version_minor.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): StreamerContext.GLDeviceInfo {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_gl_renderer: String? = null
                var f_gl_es_version_major: Int? = null
                var f_gl_es_version_minor: Int? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 2) { f_gl_renderer = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_gl_es_version_major = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        3 -> if (wt == 0) { f_gl_es_version_minor = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return GLDeviceInfo(gl_renderer = f_gl_renderer, gl_es_version_major = f_gl_es_version_major, gl_es_version_minor = f_gl_es_version_minor).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    /** StreamerContext.SabrContext in the original. */
    data class SabrContext(
        val type: Int? = null,
        val value: ByteArray? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            type?.let { w.writeTag(1, 0); w.writeInt32(it) }
            value?.let { w.writeTag(2, 2); w.writeBytes(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is StreamerContext.SabrContext) return false
            return type == other.type && WireCodec.bytesEquals(value, other.value) && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + type.hashCode()
            result = 31 * result + WireCodec.bytesHash(value)
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): StreamerContext.SabrContext {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_type: Int? = null
                var f_value: ByteArray? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_type = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 2) { f_value = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return SabrContext(type = f_type, value = f_value).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    /** StreamerContext.Gqa in the original. */
    data class Gqa(
        val field1: ByteArray? = null,
        val field2: StreamerContext.Gqa.Hqa? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            field1?.let { w.writeTag(1, 2); w.writeBytes(it) }
            field2?.let { w.writeTag(2, 2); w.writeMessage(it.encode()) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is StreamerContext.Gqa) return false
            return WireCodec.bytesEquals(field1, other.field1) && field2 == other.field2 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + WireCodec.bytesHash(field1)
            result = 31 * result + field2.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        /** StreamerContext.Gqa.Hqa in the original. */
        data class Hqa(
            val code: Int? = null,
            val message: String? = null,
        ) {
            /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
            var unknownFields: ByteArray = byteArrayOf()

            fun encode(): ByteArray {
                val w = WireWriter()
                code?.let { w.writeTag(1, 0); w.writeInt32(it) }
                message?.let { w.writeTag(2, 2); w.writeString(it) }
                w.writeRaw(unknownFields)
                return w.toByteArray()
            }

            override fun equals(other: Any?): Boolean {
                if (this === other) return true
                if (other !is StreamerContext.Gqa.Hqa) return false
                return code == other.code && message == other.message && WireCodec.bytesEquals(unknownFields, other.unknownFields)
            }

            override fun hashCode(): Int {
                var result = 0
                result = 31 * result + code.hashCode()
                result = 31 * result + message.hashCode()
                result = 31 * result + WireCodec.bytesHash(unknownFields)
                return result
            }

            companion object {
                fun decode(bytes: ByteArray): StreamerContext.Gqa.Hqa {
                    val r = WireReader(bytes)
                    val unk = java.io.ByteArrayOutputStream()
                    var f_code: Int? = null
                    var f_message: String? = null
                    while (!r.exhausted) {
                        val start = r.pos
                        val rawTag = r.readTag()
                        if (rawTag == -1) break
                        val wt = rawTag and 7
                        when (rawTag ushr 3) {
                            1 -> if (wt == 0) { f_code = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                            2 -> if (wt == 2) { f_message = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                            else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        }
                    }
                    return Hqa(code = f_code, message = f_message).apply { unknownFields = unk.toByteArray() }
                }
            }
        }

        companion object {
            fun decode(bytes: ByteArray): StreamerContext.Gqa {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_field1: ByteArray? = null
                var f_field2: StreamerContext.Gqa.Hqa? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 2) { f_field1 = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 2) { f_field2 = StreamerContext.Gqa.Hqa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return Gqa(field1 = f_field1, field2 = f_field2).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): StreamerContext {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_client_info: StreamerContext.ClientInfo? = null
            var f_po_token: ByteArray? = null
            var f_playback_cookie: ByteArray? = null
            var f_gp: ByteArray? = null
            val f_sabr_contexts = mutableListOf<StreamerContext.SabrContext>()
            val f_unsent_sabr_contexts = mutableListOf<Int>()
            var f_field7: String? = null
            var f_field8: StreamerContext.Gqa? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_client_info = StreamerContext.ClientInfo.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_po_token = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_playback_cookie = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_gp = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 2) { f_sabr_contexts.add(StreamerContext.SabrContext.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> when (wt) {
                        0 -> f_unsent_sabr_contexts.add(r.readVarint().toInt())
                        2 -> { val sub = WireReader(r.readBytes()); while (!sub.exhausted) f_unsent_sabr_contexts.add(sub.readVarint().toInt()) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                    7 -> if (wt == 2) { f_field7 = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 2) { f_field8 = StreamerContext.Gqa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return StreamerContext(client_info = f_client_info, po_token = f_po_token, playback_cookie = f_playback_cookie, gp = f_gp, sabr_contexts = f_sabr_contexts, unsent_sabr_contexts = f_unsent_sabr_contexts, field7 = f_field7, field8 = f_field8).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/buffered_range.proto. Tags 1-5 are REQUIRED in the original; PROTO_2 presence is still modelled with nullable fields here (a missing required field decodes as null rather than throwing, matching Square Wire's lenient decode). */
data class BufferedRange(
    val format_id: FormatId? = null,
    val start_time_ms: Long? = null,
    val duration_ms: Long? = null,
    val start_segment_index: Int? = null,
    val end_segment_index: Int? = null,
    val time_range: TimeRange? = null,
    val field9: Kob? = null,
    val field11: YPa? = null,
    val field12: YPa? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        format_id?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        start_time_ms?.let { w.writeTag(2, 0); w.writeInt64(it) }
        duration_ms?.let { w.writeTag(3, 0); w.writeInt64(it) }
        start_segment_index?.let { w.writeTag(4, 0); w.writeInt32(it) }
        end_segment_index?.let { w.writeTag(5, 0); w.writeInt32(it) }
        time_range?.let { w.writeTag(6, 2); w.writeMessage(it.encode()) }
        field9?.let { w.writeTag(9, 2); w.writeMessage(it.encode()) }
        field11?.let { w.writeTag(11, 2); w.writeMessage(it.encode()) }
        field12?.let { w.writeTag(12, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is BufferedRange) return false
        return format_id == other.format_id && start_time_ms == other.start_time_ms && duration_ms == other.duration_ms && start_segment_index == other.start_segment_index && end_segment_index == other.end_segment_index && time_range == other.time_range && field9 == other.field9 && field11 == other.field11 && field12 == other.field12 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + format_id.hashCode()
        result = 31 * result + start_time_ms.hashCode()
        result = 31 * result + duration_ms.hashCode()
        result = 31 * result + start_segment_index.hashCode()
        result = 31 * result + end_segment_index.hashCode()
        result = 31 * result + time_range.hashCode()
        result = 31 * result + field9.hashCode()
        result = 31 * result + field11.hashCode()
        result = 31 * result + field12.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): BufferedRange {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_format_id: FormatId? = null
            var f_start_time_ms: Long? = null
            var f_duration_ms: Long? = null
            var f_start_segment_index: Int? = null
            var f_end_segment_index: Int? = null
            var f_time_range: TimeRange? = null
            var f_field9: Kob? = null
            var f_field11: YPa? = null
            var f_field12: YPa? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_format_id = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_start_time_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_duration_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_start_segment_index = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_end_segment_index = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_time_range = TimeRange.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 2) { f_field9 = Kob.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    11 -> if (wt == 2) { f_field11 = YPa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    12 -> if (wt == 2) { f_field12 = YPa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return BufferedRange(format_id = f_format_id, start_time_ms = f_start_time_ms, duration_ms = f_duration_ms, start_segment_index = f_start_segment_index, end_segment_index = f_end_segment_index, time_range = f_time_range, field9 = f_field9, field11 = f_field11, field12 = f_field12).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** Same shape as BufferedRange except tag 4 is a plain INT32 and tag 5 is sequence_number (video_streaming/video_playback_abr_request.proto). */
data class Zpa(
    val format_id: FormatId? = null,
    val start_time_ms: Long? = null,
    val duration_ms: Long? = null,
    val field4: Int? = null,
    val sequence_number: Int? = null,
    val time_range: TimeRange? = null,
    val field9: Kob? = null,
    val field11: YPa? = null,
    val field12: YPa? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        format_id?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        start_time_ms?.let { w.writeTag(2, 0); w.writeInt64(it) }
        duration_ms?.let { w.writeTag(3, 0); w.writeInt64(it) }
        field4?.let { w.writeTag(4, 0); w.writeInt32(it) }
        sequence_number?.let { w.writeTag(5, 0); w.writeInt32(it) }
        time_range?.let { w.writeTag(6, 2); w.writeMessage(it.encode()) }
        field9?.let { w.writeTag(9, 2); w.writeMessage(it.encode()) }
        field11?.let { w.writeTag(11, 2); w.writeMessage(it.encode()) }
        field12?.let { w.writeTag(12, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Zpa) return false
        return format_id == other.format_id && start_time_ms == other.start_time_ms && duration_ms == other.duration_ms && field4 == other.field4 && sequence_number == other.sequence_number && time_range == other.time_range && field9 == other.field9 && field11 == other.field11 && field12 == other.field12 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + format_id.hashCode()
        result = 31 * result + start_time_ms.hashCode()
        result = 31 * result + duration_ms.hashCode()
        result = 31 * result + field4.hashCode()
        result = 31 * result + sequence_number.hashCode()
        result = 31 * result + time_range.hashCode()
        result = 31 * result + field9.hashCode()
        result = 31 * result + field11.hashCode()
        result = 31 * result + field12.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): Zpa {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_format_id: FormatId? = null
            var f_start_time_ms: Long? = null
            var f_duration_ms: Long? = null
            var f_field4: Int? = null
            var f_sequence_number: Int? = null
            var f_time_range: TimeRange? = null
            var f_field9: Kob? = null
            var f_field11: YPa? = null
            var f_field12: YPa? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_format_id = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_start_time_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_duration_ms = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_field4 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_sequence_number = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_time_range = TimeRange.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 2) { f_field9 = Kob.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    11 -> if (wt == 2) { f_field11 = YPa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    12 -> if (wt == 2) { f_field12 = YPa.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return Zpa(format_id = f_format_id, start_time_ms = f_start_time_ms, duration_ms = f_duration_ms, field4 = f_field4, sequence_number = f_sequence_number, time_range = f_time_range, field9 = f_field9, field11 = f_field11, field12 = f_field12).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/video_playback_abr_request.proto. */
data class Pqa(
    val format_ids: List<FormatId> = emptyList(),
    val ud: List<Zpa> = emptyList(),
    val clip_id: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in format_ids) { w.writeTag(1, 2); w.writeMessage(e.encode()) }
        for (e in ud) { w.writeTag(2, 2); w.writeMessage(e.encode()) }
        clip_id?.let { w.writeTag(3, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Pqa) return false
        return format_ids == other.format_ids && ud == other.ud && clip_id == other.clip_id && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + format_ids.hashCode()
        result = 31 * result + ud.hashCode()
        result = 31 * result + clip_id.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): Pqa {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_format_ids = mutableListOf<FormatId>()
            val f_ud = mutableListOf<Zpa>()
            var f_clip_id: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_format_ids.add(FormatId.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_ud.add(Zpa.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_clip_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return Pqa(format_ids = f_format_ids, ud = f_ud, clip_id = f_clip_id).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/video_playback_abr_request.proto. Field names Lj/MZ are pre-obfuscated at source and carried as-is. */
data class Lo(
    val format_id: FormatId? = null,
    val Lj: Int? = null,
    val sequence_number: Int? = null,
    val field4: Lo.Field4? = null,
    val MZ: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        format_id?.let { w.writeTag(1, 2); w.writeMessage(it.encode()) }
        Lj?.let { w.writeTag(2, 0); w.writeInt32(it) }
        sequence_number?.let { w.writeTag(3, 0); w.writeInt32(it) }
        field4?.let { w.writeTag(4, 2); w.writeMessage(it.encode()) }
        MZ?.let { w.writeTag(5, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Lo) return false
        return format_id == other.format_id && Lj == other.Lj && sequence_number == other.sequence_number && field4 == other.field4 && MZ == other.MZ && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + format_id.hashCode()
        result = 31 * result + Lj.hashCode()
        result = 31 * result + sequence_number.hashCode()
        result = 31 * result + field4.hashCode()
        result = 31 * result + MZ.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** Lo.Field4 in the original. */
    data class Field4(
        val field1: Int? = null,
        val field2: Int? = null,
        val field3: Int? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            field1?.let { w.writeTag(1, 0); w.writeInt32(it) }
            field2?.let { w.writeTag(2, 0); w.writeInt32(it) }
            field3?.let { w.writeTag(3, 0); w.writeInt32(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is Lo.Field4) return false
            return field1 == other.field1 && field2 == other.field2 && field3 == other.field3 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + field1.hashCode()
            result = 31 * result + field2.hashCode()
            result = 31 * result + field3.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): Lo.Field4 {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_field1: Int? = null
                var f_field2: Int? = null
                var f_field3: Int? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_field1 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_field2 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        3 -> if (wt == 0) { f_field3 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return Field4(field1 = f_field1, field2 = f_field2, field3 = f_field3).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): Lo {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_format_id: FormatId? = null
            var f_Lj: Int? = null
            var f_sequence_number: Int? = null
            var f_field4: Lo.Field4? = null
            var f_MZ: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_format_id = FormatId.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_Lj = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_sequence_number = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 2) { f_field4 = Lo.Field4.decode(r.readBytes()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_MZ = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return Lo(format_id = f_format_id, Lj = f_Lj, sequence_number = f_sequence_number, field4 = f_field4, MZ = f_MZ).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/video_playback_abr_request.proto. */
data class OQa(
    val field1: List<String> = emptyList(),
    val field2: ByteArray? = null,
    val field3: String? = null,
    val field4: Int? = null,
    val field5: Int? = null,
    val field6: String? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in field1) { w.writeTag(1, 2); w.writeString(e) }
        field2?.let { w.writeTag(2, 2); w.writeBytes(it) }
        field3?.let { w.writeTag(3, 2); w.writeString(it) }
        field4?.let { w.writeTag(4, 0); w.writeInt32(it) }
        field5?.let { w.writeTag(5, 0); w.writeInt32(it) }
        field6?.let { w.writeTag(6, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is OQa) return false
        return field1 == other.field1 && WireCodec.bytesEquals(field2, other.field2) && field3 == other.field3 && field4 == other.field4 && field5 == other.field5 && field6 == other.field6 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + field1.hashCode()
        result = 31 * result + WireCodec.bytesHash(field2)
        result = 31 * result + field3.hashCode()
        result = 31 * result + field4.hashCode()
        result = 31 * result + field5.hashCode()
        result = 31 * result + field6.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): OQa {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_field1 = mutableListOf<String>()
            var f_field2: ByteArray? = null
            var f_field3: String? = null
            var f_field4: Int? = null
            var f_field5: Int? = null
            var f_field6: String? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_field1.add(r.readString()) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_field2 = r.readBytes() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 2) { f_field3 = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    4 -> if (wt == 0) { f_field4 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_field5 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    6 -> if (wt == 2) { f_field6 = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return OQa(field1 = f_field1, field2 = f_field2, field3 = f_field3, field4 = f_field4, field5 = f_field5, field6 = f_field6).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/buffered_range.proto. */
data class Kob(
    val EW: List<Kob.Pa> = emptyList(),
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in EW) { w.writeTag(1, 2); w.writeMessage(e.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Kob) return false
        return EW == other.EW && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + EW.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** Kob.Pa in the original: 2 lmt UINT64. */
    data class Pa(
        val video_id: String? = null,
        val lmt: Long? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            video_id?.let { w.writeTag(1, 2); w.writeString(it) }
            lmt?.let { w.writeTag(2, 0); w.writeUInt64(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is Kob.Pa) return false
            return video_id == other.video_id && lmt == other.lmt && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + video_id.hashCode()
            result = 31 * result + lmt.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): Kob.Pa {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_video_id: String? = null
                var f_lmt: Long? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 2) { f_video_id = r.readString() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_lmt = r.readVarint() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return Pa(video_id = f_video_id, lmt = f_lmt).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): Kob {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_EW = mutableListOf<Kob.Pa>()
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_EW.add(Kob.Pa.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return Kob(EW = f_EW).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/buffered_range.proto. */
data class YPa(
    val field1: Int? = null,
    val field2: Int? = null,
    val field3: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        field1?.let { w.writeTag(1, 0); w.writeInt32(it) }
        field2?.let { w.writeTag(2, 0); w.writeInt32(it) }
        field3?.let { w.writeTag(3, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is YPa) return false
        return field1 == other.field1 && field2 == other.field2 && field3 == other.field3 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + field1.hashCode()
        result = 31 * result + field2.hashCode()
        result = 31 * result + field3.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    companion object {
        fun decode(bytes: ByteArray): YPa {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            var f_field1: Int? = null
            var f_field2: Int? = null
            var f_field3: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) { f_field1 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 0) { f_field2 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    3 -> if (wt == 0) { f_field3 = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return YPa(field1 = f_field1, field2 = f_field2, field3 = f_field3).apply { unknownFields = unk.toByteArray() }
        }
    }
}

/** video_streaming/media_capabilities.proto. */
data class MediaCapabilities(
    val video_format_capabilities: List<MediaCapabilities.VideoFormatCapability> = emptyList(),
    val audio_format_capabilities: List<MediaCapabilities.AudioFormatCapability> = emptyList(),
    val hdr_mode_bitmask: Int? = null,
) {
    /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (e in video_format_capabilities) { w.writeTag(1, 2); w.writeMessage(e.encode()) }
        for (e in audio_format_capabilities) { w.writeTag(2, 2); w.writeMessage(e.encode()) }
        hdr_mode_bitmask?.let { w.writeTag(5, 0); w.writeInt32(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is MediaCapabilities) return false
        return video_format_capabilities == other.video_format_capabilities && audio_format_capabilities == other.audio_format_capabilities && hdr_mode_bitmask == other.hdr_mode_bitmask && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var result = 0
        result = 31 * result + video_format_capabilities.hashCode()
        result = 31 * result + audio_format_capabilities.hashCode()
        result = 31 * result + hdr_mode_bitmask.hashCode()
        result = 31 * result + WireCodec.bytesHash(unknownFields)
        return result
    }

    /** MediaCapabilities.VideoFormatCapability in the original. */
    data class VideoFormatCapability(
        val video_codec: Int? = null,
        val max_height: Int? = null,
        val max_width: Int? = null,
        val max_framerate: Int? = null,
        val max_bitrate_bps: Int? = null,
        val is_10_bit_supported: Boolean? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            video_codec?.let { w.writeTag(1, 0); w.writeInt32(it) }
            max_height?.let { w.writeTag(3, 0); w.writeInt32(it) }
            max_width?.let { w.writeTag(4, 0); w.writeInt32(it) }
            max_framerate?.let { w.writeTag(11, 0); w.writeInt32(it) }
            max_bitrate_bps?.let { w.writeTag(12, 0); w.writeInt32(it) }
            is_10_bit_supported?.let { w.writeTag(15, 0); w.writeBool(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is MediaCapabilities.VideoFormatCapability) return false
            return video_codec == other.video_codec && max_height == other.max_height && max_width == other.max_width && max_framerate == other.max_framerate && max_bitrate_bps == other.max_bitrate_bps && is_10_bit_supported == other.is_10_bit_supported && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + video_codec.hashCode()
            result = 31 * result + max_height.hashCode()
            result = 31 * result + max_width.hashCode()
            result = 31 * result + max_framerate.hashCode()
            result = 31 * result + max_bitrate_bps.hashCode()
            result = 31 * result + is_10_bit_supported.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): MediaCapabilities.VideoFormatCapability {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_video_codec: Int? = null
                var f_max_height: Int? = null
                var f_max_width: Int? = null
                var f_max_framerate: Int? = null
                var f_max_bitrate_bps: Int? = null
                var f_is_10_bit_supported: Boolean? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_video_codec = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        3 -> if (wt == 0) { f_max_height = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        4 -> if (wt == 0) { f_max_width = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        11 -> if (wt == 0) { f_max_framerate = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        12 -> if (wt == 0) { f_max_bitrate_bps = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        15 -> if (wt == 0) { f_is_10_bit_supported = r.readVarint() != 0L } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return VideoFormatCapability(video_codec = f_video_codec, max_height = f_max_height, max_width = f_max_width, max_framerate = f_max_framerate, max_bitrate_bps = f_max_bitrate_bps, is_10_bit_supported = f_is_10_bit_supported).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    /** MediaCapabilities.AudioFormatCapability in the original. */
    data class AudioFormatCapability(
        val audio_codec: Int? = null,
        val num_channels: Int? = null,
        val max_bitrate_bps: Int? = null,
        val spatial_capability_bitmask: Int? = null,
    ) {
        /** Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the equals/hashCode below, mirroring Square Wire, whose Message.equals includes unknownFields. */
        var unknownFields: ByteArray = byteArrayOf()

        fun encode(): ByteArray {
            val w = WireWriter()
            audio_codec?.let { w.writeTag(1, 0); w.writeInt32(it) }
            num_channels?.let { w.writeTag(2, 0); w.writeInt32(it) }
            max_bitrate_bps?.let { w.writeTag(3, 0); w.writeInt32(it) }
            spatial_capability_bitmask?.let { w.writeTag(6, 0); w.writeInt32(it) }
            w.writeRaw(unknownFields)
            return w.toByteArray()
        }

        override fun equals(other: Any?): Boolean {
            if (this === other) return true
            if (other !is MediaCapabilities.AudioFormatCapability) return false
            return audio_codec == other.audio_codec && num_channels == other.num_channels && max_bitrate_bps == other.max_bitrate_bps && spatial_capability_bitmask == other.spatial_capability_bitmask && WireCodec.bytesEquals(unknownFields, other.unknownFields)
        }

        override fun hashCode(): Int {
            var result = 0
            result = 31 * result + audio_codec.hashCode()
            result = 31 * result + num_channels.hashCode()
            result = 31 * result + max_bitrate_bps.hashCode()
            result = 31 * result + spatial_capability_bitmask.hashCode()
            result = 31 * result + WireCodec.bytesHash(unknownFields)
            return result
        }

        companion object {
            fun decode(bytes: ByteArray): MediaCapabilities.AudioFormatCapability {
                val r = WireReader(bytes)
                val unk = java.io.ByteArrayOutputStream()
                var f_audio_codec: Int? = null
                var f_num_channels: Int? = null
                var f_max_bitrate_bps: Int? = null
                var f_spatial_capability_bitmask: Int? = null
                while (!r.exhausted) {
                    val start = r.pos
                    val rawTag = r.readTag()
                    if (rawTag == -1) break
                    val wt = rawTag and 7
                    when (rawTag ushr 3) {
                        1 -> if (wt == 0) { f_audio_codec = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        2 -> if (wt == 0) { f_num_channels = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        3 -> if (wt == 0) { f_max_bitrate_bps = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        6 -> if (wt == 0) { f_spatial_capability_bitmask = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                        else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    }
                }
                return AudioFormatCapability(audio_codec = f_audio_codec, num_channels = f_num_channels, max_bitrate_bps = f_max_bitrate_bps, spatial_capability_bitmask = f_spatial_capability_bitmask).apply { unknownFields = unk.toByteArray() }
            }
        }
    }

    companion object {
        fun decode(bytes: ByteArray): MediaCapabilities {
            val r = WireReader(bytes)
            val unk = java.io.ByteArrayOutputStream()
            val f_video_format_capabilities = mutableListOf<MediaCapabilities.VideoFormatCapability>()
            val f_audio_format_capabilities = mutableListOf<MediaCapabilities.AudioFormatCapability>()
            var f_hdr_mode_bitmask: Int? = null
            while (!r.exhausted) {
                val start = r.pos
                val rawTag = r.readTag()
                if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) { f_video_format_capabilities.add(MediaCapabilities.VideoFormatCapability.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    2 -> if (wt == 2) { f_audio_format_capabilities.add(MediaCapabilities.AudioFormatCapability.decode(r.readBytes())) } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    5 -> if (wt == 0) { f_hdr_mode_bitmask = r.readVarint().toInt() } else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return MediaCapabilities(video_format_capabilities = f_video_format_capabilities, audio_format_capabilities = f_audio_format_capabilities, hdr_mode_bitmask = f_hdr_mode_bitmask).apply { unknownFields = unk.toByteArray() }
        }
    }
}
