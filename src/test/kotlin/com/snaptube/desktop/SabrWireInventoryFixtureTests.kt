package com.snaptube.desktop

import com.snaptube.desktop.extractor.sabr.wire.AudioQuality
import com.snaptube.desktop.extractor.sabr.wire.AuthorizedFormat
import com.snaptube.desktop.extractor.sabr.wire.BufferedRange
import com.snaptube.desktop.extractor.sabr.wire.ClientAbrState
import com.snaptube.desktop.extractor.sabr.wire.ClientFormFactor
import com.snaptube.desktop.extractor.sabr.wire.CryptoParams
import com.snaptube.desktop.extractor.sabr.wire.CryptoParamsCompressionType
import com.snaptube.desktop.extractor.sabr.wire.DataError
import com.snaptube.desktop.extractor.sabr.wire.DataParams
import com.snaptube.desktop.extractor.sabr.wire.DataSourceInfo
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.HttpHeader
import com.snaptube.desktop.extractor.sabr.wire.IdentifierToken
import com.snaptube.desktop.extractor.sabr.wire.InnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.KeyValue
import com.snaptube.desktop.extractor.sabr.wire.KeyValuePair
import com.snaptube.desktop.extractor.sabr.wire.Kob
import com.snaptube.desktop.extractor.sabr.wire.Lo
import com.snaptube.desktop.extractor.sabr.wire.MediaCapabilities
import com.snaptube.desktop.extractor.sabr.wire.MediaPacket
import com.snaptube.desktop.extractor.sabr.wire.NetworkMeteredState
import com.snaptube.desktop.extractor.sabr.wire.OQa
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeader
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeaderType
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeResponse
import com.snaptube.desktop.extractor.sabr.wire.OnesieProxyStatus
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequestTarget
import com.snaptube.desktop.extractor.sabr.wire.PlaybackAudioRouteOutputType
import com.snaptube.desktop.extractor.sabr.wire.PlaybackAuthorization
import com.snaptube.desktop.extractor.sabr.wire.PlaybackCookie
import com.snaptube.desktop.extractor.sabr.wire.PlaybackStartPolicy
import com.snaptube.desktop.extractor.sabr.wire.Pqa
import com.snaptube.desktop.extractor.sabr.wire.Range
import com.snaptube.desktop.extractor.sabr.wire.ReloadPlaybackContext
import com.snaptube.desktop.extractor.sabr.wire.ReloadPlaybackParams
import com.snaptube.desktop.extractor.sabr.wire.RequestCancellationPolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrContextSendingPolicy
import com.snaptube.desktop.extractor.sabr.wire.SnackbarMessage
import com.snaptube.desktop.extractor.sabr.wire.StreamInfo
import com.snaptube.desktop.extractor.sabr.wire.StreamProtectionStatus
import com.snaptube.desktop.extractor.sabr.wire.StreamType
import com.snaptube.desktop.extractor.sabr.wire.StreamerContext
import com.snaptube.desktop.extractor.sabr.wire.TimeRange
import com.snaptube.desktop.extractor.sabr.wire.UstreamerFlags
import com.snaptube.desktop.extractor.sabr.wire.VideoQualitySetting
import com.snaptube.desktop.extractor.sabr.wire.YPa
import com.snaptube.desktop.extractor.sabr.wire.Zpa
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals

/**
 * K5-E: inventory-derived byte fixtures for the SABR Wire messages that
 * SabrWireCodecTests does NOT already cover with hand-built fixtures
 * (that file covers FormatId, MediaHeader, SabrError, SabrRedirect,
 * NextRequestPolicy, VideoPlaybackAbrRequest, StreamerContext,
 * SabrContextUpdate and FormatInitializationMetadata).
 *
 * ANTI-CIRCULARITY: every fixture below was derived from the
 * field inventory in EXTRACTOR-RE.md s5.1 (field numbers + types) via
 * the committed independent Python encoder script
 * `tools/gen_fixtures.py` — a plain-protobuf encoder written from the
 * s5.1 inventory, NOT the Kotlin codec under test — using only the
 * protobuf wire rules stated there / in WireCodec's docs:
 *   tag byte(s) = varint(field_number shl 3 or wire_type),
 *   wire types: varint=0, fixed64=1, length-delimited=2, fixed32=5,
 *   varint = 7 bits per byte, little-endian groups, high bit = continue,
 *   INT32/INT64 = plain varint of the sign-extended value (a negative
 *   INT32 therefore takes 10 bytes), SINT32 = zigzag, FLOAT = little-
 *   endian fixed32 of the raw IEEE-754 bits, STRING/BYTES/message =
 *   varint length + raw bytes, repeated numeric = unpacked.
 * Each fixture carries its derivation in comments: those per-fixture
 * arithmetic notes are the hand-derived anchors against which the
 * encoder's output was checked. NONE of the byte
 * arrays was produced by running the codec under test. Every test
 * asserts BOTH decode(fixture) == expected AND encode(expected) ==
 * fixture, so a codec that disagrees with the inventory fails here even
 * if it is self-consistent.
 */
class SabrWireInventoryFixtureTests {

    /** Byte literals without per-byte .toByte() noise (same helper as SabrWireCodecTests). */
    private fun bytes(vararg v: Int): ByteArray = ByteArray(v.size) { v[it].toByte() }

    private fun <T> check(
        fixture: ByteArray,
        expected: T,
        decode: (ByteArray) -> T,
        encode: (T) -> ByteArray
    ) {
        val decoded = decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, encode(decoded))
    }

    // ==================================================================
    // Shared / leaf messages (misc/common.proto, time_range.proto)
    // ==================================================================

    @Test
    fun rangeFixture() {
        // Inventory: Range = 1 legacy_start, 2 legacy_end, 3 start, 4 end, all INT32.
        // f1 tag 0x08; -1 as sign-extended INT32 varint = 10 bytes FF*9 01.
        // f2 tag 0x10; 300 = 44 + 2*128 -> AC 02. f3 tag 0x18; 5. f4 tag 0x20; 99 = 0x63.
        val fixture = bytes(
            0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01,
            0x10, 0xAC, 0x02, 0x18, 0x05, 0x20, 0x63
        )
        check(fixture, Range(legacy_start = -1, legacy_end = 300, start = 5, end = 99), Range::decode, Range::encode)
    }

    @Test
    fun timeRangeFixture() {
        // Inventory: 1 start INT64, 2 duration INT64, 3 timescale INT32.
        // 90000 = 16 + 63*128 + 5*16384 -> 90 BF 05. 45000 = 72 + 95*128 + 2*16384 -> C8 DF 02.
        // timescale tag = 3<<3 = 0x18; 1000 = 104 + 7*128 -> E8 07.
        val fixture = bytes(0x08, 0x90, 0xBF, 0x05, 0x10, 0xC8, 0xDF, 0x02, 0x18, 0xE8, 0x07)
        check(fixture, TimeRange(start = 90000L, duration = 45000L, timescale = 1000), TimeRange::decode, TimeRange::encode)
    }

    @Test
    fun httpHeaderFixture() {
        // Inventory: 1 name STRING (tag 0x0A), 2 value STRING (tag 0x12).
        // "X-H" = 58 2D 48, "val" = 76 61 6C.
        val fixture = bytes(0x0A, 0x03, 0x58, 0x2D, 0x48, 0x12, 0x03, 0x76, 0x61, 0x6C)
        check(fixture, HttpHeader(name = "X-H", value = "val"), HttpHeader::decode, HttpHeader::encode)
    }

    @Test
    fun keyValuePairFixture() {
        // Inventory: 1 key STRING, 2 value STRING. "k1" = 6B 31, "v1" = 76 31.
        val fixture = bytes(0x0A, 0x02, 0x6B, 0x31, 0x12, 0x02, 0x76, 0x31)
        check(fixture, KeyValuePair(key = "k1", value = "v1"), KeyValuePair::decode, KeyValuePair::encode)
    }

    @Test
    fun keyValueFixture() {
        // Inventory (dywx/media_data.proto): 1 key STRING, 2 value STRING, 3 binaryValue BYTES.
        // f3 tag = 3<<3|2 = 0x1A, len 2, raw DE AD.
        val fixture = bytes(0x0A, 0x01, 0x6B, 0x12, 0x01, 0x76, 0x1A, 0x02, 0xDE, 0xAD)
        check(
            fixture,
            KeyValue(key = "k", value = "v", binaryValue = bytes(0xDE, 0xAD)),
            KeyValue::decode, KeyValue::encode
        )
    }

    @Test
    fun identifierTokenFixture() {
        // Inventory: 1 request_number INT32, 5 field5 INT32 (note the tag gap: no fields 2-4).
        // f1 tag 0x08; 300 -> AC 02. f5 tag = 5<<3 = 0x28; 7.
        val fixture = bytes(0x08, 0xAC, 0x02, 0x28, 0x07)
        check(fixture, IdentifierToken(request_number = 300, field5 = 7), IdentifierToken::decode, IdentifierToken::encode)
    }

    @Test
    fun authorizedFormatFixture() {
        // Inventory: 1 track_type INT32, 2 is_hdr BOOL. is_hdr=false is PRESENT
        // (PROTO_2), so it still encodes as tag 0x10 + 0x00.
        val fixture = bytes(0x08, 0x02, 0x10, 0x00)
        check(fixture, AuthorizedFormat(track_type = 2, is_hdr = false), AuthorizedFormat::decode, AuthorizedFormat::encode)
    }

    @Test
    fun playbackAuthorizationFixture() {
        // Inventory: 1 authorized_formats List<AuthorizedFormat> repeated,
        // 2 sabr_license_constraint BYTES.
        // f1 tag 0x0A, len 4: AuthorizedFormat{1: 1 -> 08 01; 2: true -> 10 01}.
        // f2 tag 0x12, len 1, 0x0A.
        val fixture = bytes(0x0A, 0x04, 0x08, 0x01, 0x10, 0x01, 0x12, 0x01, 0x0A)
        check(
            fixture,
            PlaybackAuthorization(
                authorized_formats = listOf(AuthorizedFormat(track_type = 1, is_hdr = true)),
                sabr_license_constraint = bytes(0x0A)
            ),
            PlaybackAuthorization::decode, PlaybackAuthorization::encode
        )
    }

    @Test
    fun snackbarMessageFixture() {
        // Inventory: 1 content INT32. tag 0x08; 17 = 0x11.
        val fixture = bytes(0x08, 0x11)
        check(fixture, SnackbarMessage(content = 17), SnackbarMessage::decode, SnackbarMessage::encode)
    }

    // ==================================================================
    // Data messages (dywx/media_data.proto)
    // ==================================================================

    @Test
    fun dataParamsFixture() {
        // Inventory: 1 url STRING req; 2 startPosition, 3 endPosition, 4 startTimeMs,
        // 5 length (INT64); 6 timeoutMs INT32; 7 selectStreamTypes List<StreamType>
        // repeated enum (unpacked); 8 headers, 9 options List<KeyValue>; 10 requestMethod STRING.
        // f1 0x0A len 9 "https://x". f2 0x10 10. f3 0x18 20. f4 0x20 30. f5 0x28 40.
        // f6 tag 0x30; 5000 = 8 + 39*128 -> 88 27. f7 tag 0x38, VIDEO=1 then AUDIO=2.
        // f8 tag 0x42 len 6: KeyValue{"h","1"} = 0A 01 68 12 01 31.
        // f9 tag 0x4A len 6: KeyValue{key "o", binaryValue [03]} = 0A 01 6F 1A 01 03.
        // f10 tag = 10<<3|2 = 0x52, len 3, "GET".
        val fixture = bytes(
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x78,
            0x10, 0x0A, 0x18, 0x14, 0x20, 0x1E, 0x28, 0x28,
            0x30, 0x88, 0x27, 0x38, 0x01, 0x38, 0x02,
            0x42, 0x06, 0x0A, 0x01, 0x68, 0x12, 0x01, 0x31,
            0x4A, 0x06, 0x0A, 0x01, 0x6F, 0x1A, 0x01, 0x03,
            0x52, 0x03, 0x47, 0x45, 0x54
        )
        check(
            fixture,
            DataParams(
                url = "https://x", startPosition = 10L, endPosition = 20L, startTimeMs = 30L,
                length = 40L, timeoutMs = 5000,
                selectStreamTypes = listOf(StreamType.VIDEO, StreamType.AUDIO),
                headers = listOf(KeyValue(key = "h", value = "1")),
                options = listOf(KeyValue(key = "o", binaryValue = bytes(0x03))),
                requestMethod = "GET"
            ),
            DataParams::decode, DataParams::encode
        )
    }

    @Test
    fun mediaPacketFixture() {
        // Inventory: 1 streamType StreamType; 2 startTimeMs; 4 durationMs; 5 totalDurations;
        // 6 offset; 7 sequenceNumber INT32; 8 data BYTES. (No field 3 in the inventory.)
        // f1 0x08, AUDIO=2. f2 0x10, 100. f4 tag 0x20; 200 = 72+1*128 -> C8 01.
        // f5 tag 0x28; 300 -> AC 02. f6 tag 0x30; 400 = 16+3*128 -> 90 03.
        // f7 tag 0x38; 5. f8 tag 0x42, len 3, 01 02 03.
        val fixture = bytes(
            0x08, 0x02, 0x10, 0x64, 0x20, 0xC8, 0x01, 0x28, 0xAC, 0x02,
            0x30, 0x90, 0x03, 0x38, 0x05, 0x42, 0x03, 0x01, 0x02, 0x03
        )
        check(
            fixture,
            MediaPacket(
                streamType = StreamType.AUDIO, startTimeMs = 100L, durationMs = 200L,
                totalDurations = 300L, offset = 400L, sequenceNumber = 5, data = bytes(0x01, 0x02, 0x03)
            ),
            MediaPacket::decode, MediaPacket::encode
        )
    }

    @Test
    fun streamInfoFixture() {
        // Inventory: 1 streamId STRING req; 2 streamType req; 3 mineType; 4 quality; 5 language.
        // "audio" (5), AUDIO=2, "audio/mp4" (9), "128k" (4), "en" (2).
        val fixture = bytes(
            0x0A, 0x05, 0x61, 0x75, 0x64, 0x69, 0x6F, 0x10, 0x02,
            0x1A, 0x09, 0x61, 0x75, 0x64, 0x69, 0x6F, 0x2F, 0x6D, 0x70, 0x34,
            0x22, 0x04, 0x31, 0x32, 0x38, 0x6B, 0x2A, 0x02, 0x65, 0x6E
        )
        check(
            fixture,
            StreamInfo(
                streamId = "audio", streamType = StreamType.AUDIO, mineType = "audio/mp4",
                quality = "128k", language = "en"
            ),
            StreamInfo::decode, StreamInfo::encode
        )
    }

    @Test
    fun dataSourceInfoFixture() {
        // Inventory: 1 streamInfos List<StreamInfo>; 2 contentLength INT64; 3 timeMs INT64;
        // 4 metadata List<KeyValue>; 5 statusCode INT32.
        // f1 0x0A len 30: StreamInfo{"video", VIDEO=1, "video/mp4", "720p", "en"} =
        //   0A 05 video | 10 01 | 1A 09 video/mp4 | 22 04 720p | 2A 02 en.
        // f2 0x10; 12345 = 57 + 96*128 -> B9 60. f3 0x18; 60000 -> E0 D4 03.
        // f4 tag 0x22 len 6: KeyValue{"m","n"}. f5 tag 0x28; 200 -> C8 01.
        val fixture = bytes(
            0x0A, 0x1E, 0x0A, 0x05, 0x76, 0x69, 0x64, 0x65, 0x6F, 0x10, 0x01,
            0x1A, 0x09, 0x76, 0x69, 0x64, 0x65, 0x6F, 0x2F, 0x6D, 0x70, 0x34,
            0x22, 0x04, 0x37, 0x32, 0x30, 0x70, 0x2A, 0x02, 0x65, 0x6E,
            0x10, 0xB9, 0x60, 0x18, 0xE0, 0xD4, 0x03,
            0x22, 0x06, 0x0A, 0x01, 0x6D, 0x12, 0x01, 0x6E,
            0x28, 0xC8, 0x01
        )
        check(
            fixture,
            DataSourceInfo(
                streamInfos = listOf(
                    StreamInfo(
                        streamId = "video", streamType = StreamType.VIDEO, mineType = "video/mp4",
                        quality = "720p", language = "en"
                    )
                ),
                contentLength = 12345L, timeMs = 60000L,
                metadata = listOf(KeyValue(key = "m", value = "n")),
                statusCode = 200
            ),
            DataSourceInfo::decode, DataSourceInfo::encode
        )
    }

    @Test
    fun dataErrorFixture() {
        // Inventory: 1 code INT32 req; 2 message STRING; 3 details STRING.
        // 404 = 20 + 3*128 -> 94 03. "nf", "d".
        val fixture = bytes(0x08, 0x94, 0x03, 0x12, 0x02, 0x6E, 0x66, 0x1A, 0x01, 0x64)
        check(fixture, DataError(code = 404, message = "nf", details = "d"), DataError::decode, DataError::encode)
    }

    // ==================================================================
    // Request-side messages
    // ==================================================================

    @Test
    fun clientAbrStateFixture() {
        // Inventory (47 fields; this fixture exercises 24 of them, incl. the
        // schema's only SINT32 and one FLOAT):
        // 13 time_since_last_manual_format_selection_ms INT64: tag varint 13<<3=104 -> 0x68;
        //   123456 = 64 + 68*128 + 7*16384 -> C0 C4 07.
        // 14 last_manual_direction SINT32: tag 112 -> 0x70; -3 zigzag = ( -3 shl 1) xor (-3 shr 31) = 5.
        // 16 last_manual_selected_resolution: tag varint 128 -> 80 01; 1080 = 56 + 8*128 -> B8 08.
        // 17 detailed_network_type: tag 136 -> 88 01; 4.
        // 18 client_viewport_width: tag 144 -> 90 01; 1920 = 0 + 15*128 -> 80 0F.
        // 19 client_viewport_height: tag 152 -> 98 01; 1080 -> B8 08.
        // 20 client_bitrate_cap_bytes_per_sec INT64: tag 160 -> A0 01;
        //   8000000 = 0 + 66*128 + 61*16384 + 3*2097152 -> 80 A4 E8 03... (7-bit groups of
        //   8000000: 0, 66, 61, 3 -> bytes 80 A4 E8 03 with continuation bits: 80 A4 E8 03).
        // 21 sticky_resolution: tag 168 -> A8 01; 720 = 80 + 5*128 -> D0 05.
        // 22 client_viewport_is_flexible BOOL=false: tag 176 -> B0 01; 00.
        // 23 bandwidth_estimate INT64: tag 184 -> B8 01; 5000000 -> C0 96 B1 02.
        // 24 min_audio_quality AudioQuality LOW=10: tag 192 -> C0 01; 0A.
        // 25 max_audio_quality HIGH=30: tag 200 -> C8 01; 1E.
        // 26 video_quality_setting HIGHER_QUALITY=1: tag 208 -> D0 01; 01.
        // 27 audio_route BUILT_IN_SPEAKER=5: tag 216 -> D8 01; 05.
        // 28 player_time_ms INT64: tag 224 -> E0 01; 42000 = 16 + 76*128 + 2*16384 -> 90 C8 02.
        // 30 data_saver_mode BOOL: tag 240 -> F0 01; 01.
        // 32 network_metered_state METERED=2: tag varint 256 -> 80 02; 02.
        // 34 visibility: tag 272 -> 90 02; 01.
        // 35 playback_rate FLOAT: tag = 35<<3|5 = 285 -> 9D 02; 1.5f bits 0x3FC00000, LE = 00 00 C0 3F.
        // 40 enabled_track_types_bitfield: tag 320 -> C0 02; 1.
        // 46 drc_enabled BOOL: tag 368 -> F0 02; 01.
        // 63 sabr_license_constraint BYTES: tag = 63<<3|2 = 506 -> FA 03; len 1, 07.
        // 69 audio_track_id STRING: tag = 69<<3|2 = 554 -> AA 04; len 2, "en".
        // 79 playback_authorization message: tag = 79<<3|2 = 634 -> FA 04; len 6:
        //   PlaybackAuthorization{ AuthorizedFormat{0,false} = 08 00 10 00 } = 0A 04 08 00 10 00.
        val fixture = bytes(
            0x68, 0xC0, 0xC4, 0x07, 0x70, 0x05, 0x80, 0x01, 0xB8, 0x08, 0x88, 0x01, 0x04,
            0x90, 0x01, 0x80, 0x0F, 0x98, 0x01, 0xB8, 0x08, 0xA0, 0x01, 0x80, 0xA4, 0xE8, 0x03,
            0xA8, 0x01, 0xD0, 0x05, 0xB0, 0x01, 0x00, 0xB8, 0x01, 0xC0, 0x96, 0xB1, 0x02,
            0xC0, 0x01, 0x0A, 0xC8, 0x01, 0x1E, 0xD0, 0x01, 0x01, 0xD8, 0x01, 0x05,
            0xE0, 0x01, 0x90, 0xC8, 0x02, 0xF0, 0x01, 0x01, 0x80, 0x02, 0x02, 0x90, 0x02, 0x01,
            0x9D, 0x02, 0x00, 0x00, 0xC0, 0x3F, 0xC0, 0x02, 0x01, 0xF0, 0x02, 0x01,
            0xFA, 0x03, 0x01, 0x07, 0xAA, 0x04, 0x02, 0x65, 0x6E,
            0xFA, 0x04, 0x06, 0x0A, 0x04, 0x08, 0x00, 0x10, 0x00
        )
        check(
            fixture,
            ClientAbrState(
                time_since_last_manual_format_selection_ms = 123456L,
                last_manual_direction = -3,
                last_manual_selected_resolution = 1080,
                detailed_network_type = 4,
                client_viewport_width = 1920,
                client_viewport_height = 1080,
                client_bitrate_cap_bytes_per_sec = 8_000_000L,
                sticky_resolution = 720,
                client_viewport_is_flexible = false,
                bandwidth_estimate = 5_000_000L,
                min_audio_quality = AudioQuality.AUDIO_QUALITY_LOW,
                max_audio_quality = AudioQuality.AUDIO_QUALITY_HIGH,
                video_quality_setting = VideoQualitySetting.VIDEO_QUALITY_SETTING_HIGHER_QUALITY,
                audio_route = PlaybackAudioRouteOutputType.PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BUILT_IN_SPEAKER,
                player_time_ms = 42_000L,
                data_saver_mode = true,
                network_metered_state = NetworkMeteredState.NETWORK_METERED_STATE_METERED,
                visibility = 1,
                playback_rate = 1.5f,
                enabled_track_types_bitfield = 1,
                drc_enabled = true,
                sabr_license_constraint = bytes(0x07),
                audio_track_id = "en",
                playback_authorization = PlaybackAuthorization(
                    authorized_formats = listOf(AuthorizedFormat(track_type = 0, is_hdr = false))
                )
            ),
            ClientAbrState::decode, ClientAbrState::encode
        )
    }

    @Test
    fun clientInfoFixture() {
        // Inventory (StreamerContext.ClientInfo): 12 device_make, 13 device_model (STRING);
        // 16 client_name INT32; 17 client_version, 18 os_name, 19 os_version,
        // 21 accept_language, 22 accept_region (STRING); 37 screen_width_points,
        // 38 screen_height_points (INT32); 39 screen_width_inches, 40 screen_height_inches
        // (FLOAT, wire type 5); 41 screen_pixel_density INT32; 46 client_form_factor enum;
        // 50 gmscore_version_code; 55 window_width_points; 56 window_height_points;
        // 64 android_sdk_version; 65 screen_density_float FLOAT; 67 utc_offset_minutes INT64;
        // 80 time_zone, 92 chipset (STRING); 102 gl_device_info message.
        // Tag derivations (varint of n<<3|wt): 12|2 -> 0x62; 13|2 -> 0x6A; 16|0 -> 80 01;
        // 17|2 -> 8A 01; 18|2 -> 92 01; 19|2 -> 9A 01; 21|2 -> AA 01; 22|2 -> B2 01;
        // 37|0 -> A8 02 (1080 -> B8 08); 38|0 -> B0 02 (2400 = 60 + 18*128 -> E0 12);
        // 39|5 -> BD 02, 2.5f bits 0x40200000 LE 00 00 20 40;
        // 40|5 -> C5 02, 5.5f bits 0x40B00000 LE 00 00 B0 40;
        // 41|0 -> C8 02 (420 = 36 + 3*128 -> A4 03); 46|0 -> F0 02, VAL1=1;
        // 50|0 -> 90 03, 24; 55|0 -> B8 03, 1080; 56|0 -> C0 03, 2400;
        // 64|0 -> 80 04, 34; 65|5 -> 8D 04, 2.625f bits 0x40280000 LE 00 00 28 40;
        // 67|0 -> 98 04, 360 -> E8 02; 80|2 -> 82 05, "UTC"; 92|2 -> E2 05, "x";
        // 102|2 -> B2 06, len 12: GLDeviceInfo{"Adreno",3,2} (see glDeviceInfoFixture).
        val fixture = bytes(
            0x62, 0x06, 0x47, 0x6F, 0x6F, 0x67, 0x6C, 0x65,
            0x6A, 0x05, 0x50, 0x69, 0x78, 0x65, 0x6C,
            0x80, 0x01, 0x01,
            0x8A, 0x01, 0x03, 0x32, 0x2E, 0x30,
            0x92, 0x01, 0x07, 0x41, 0x6E, 0x64, 0x72, 0x6F, 0x69, 0x64,
            0x9A, 0x01, 0x02, 0x31, 0x34,
            0xAA, 0x01, 0x02, 0x65, 0x6E,
            0xB2, 0x01, 0x02, 0x55, 0x53,
            0xA8, 0x02, 0xB8, 0x08,
            0xB0, 0x02, 0xE0, 0x12,
            0xBD, 0x02, 0x00, 0x00, 0x20, 0x40,
            0xC5, 0x02, 0x00, 0x00, 0xB0, 0x40,
            0xC8, 0x02, 0xA4, 0x03,
            0xF0, 0x02, 0x01,
            0x90, 0x03, 0x18,
            0xB8, 0x03, 0xB8, 0x08,
            0xC0, 0x03, 0xE0, 0x12,
            0x80, 0x04, 0x22,
            0x8D, 0x04, 0x00, 0x00, 0x28, 0x40,
            0x98, 0x04, 0xE8, 0x02,
            0x82, 0x05, 0x03, 0x55, 0x54, 0x43,
            0xE2, 0x05, 0x01, 0x78,
            0xB2, 0x06, 0x0C, 0x0A, 0x06, 0x41, 0x64, 0x72, 0x65, 0x6E, 0x6F, 0x10, 0x03, 0x18, 0x02
        )
        check(
            fixture,
            StreamerContext.ClientInfo(
                device_make = "Google", device_model = "Pixel", client_name = 1,
                client_version = "2.0", os_name = "Android", os_version = "14",
                accept_language = "en", accept_region = "US",
                screen_width_points = 1080, screen_height_points = 2400,
                screen_width_inches = 2.5f, screen_height_inches = 5.5f,
                screen_pixel_density = 420,
                client_form_factor = ClientFormFactor.FORM_FACTOR_VAL1,
                gmscore_version_code = 24,
                window_width_points = 1080, window_height_points = 2400,
                android_sdk_version = 34, screen_density_float = 2.625f,
                utc_offset_minutes = 360L, time_zone = "UTC", chipset = "x",
                gl_device_info = StreamerContext.GLDeviceInfo(
                    gl_renderer = "Adreno", gl_es_version_major = 3, gl_es_version_minor = 2
                )
            ),
            StreamerContext.ClientInfo::decode, StreamerContext.ClientInfo::encode
        )
    }

    @Test
    fun glDeviceInfoFixture() {
        // Inventory (StreamerContext.GLDeviceInfo): 1 gl_renderer STRING, 2/3 version INT32.
        val fixture = bytes(0x0A, 0x06, 0x41, 0x64, 0x72, 0x65, 0x6E, 0x6F, 0x10, 0x03, 0x18, 0x02)
        check(
            fixture,
            StreamerContext.GLDeviceInfo(gl_renderer = "Adreno", gl_es_version_major = 3, gl_es_version_minor = 2),
            StreamerContext.GLDeviceInfo::decode, StreamerContext.GLDeviceInfo::encode
        )
    }

    @Test
    fun sabrContextNestedFixture() {
        // Inventory (StreamerContext.SabrContext): 1 type INT32, 2 value BYTES.
        val fixture = bytes(0x08, 0x03, 0x12, 0x02, 0x01, 0x02)
        check(
            fixture,
            StreamerContext.SabrContext(type = 3, value = bytes(0x01, 0x02)),
            StreamerContext.SabrContext::decode, StreamerContext.SabrContext::encode
        )
    }

    @Test
    fun gqaFixture() {
        // Inventory (StreamerContext.Gqa): 1 field1 BYTES, 2 field2 Hqa message.
        // f2 len 7: Hqa{200 -> 08 C8 01; "ok" -> 12 02 6F 6B}.
        val fixture = bytes(0x0A, 0x01, 0x05, 0x12, 0x07, 0x08, 0xC8, 0x01, 0x12, 0x02, 0x6F, 0x6B)
        check(
            fixture,
            StreamerContext.Gqa(
                field1 = bytes(0x05),
                field2 = StreamerContext.Gqa.Hqa(code = 200, message = "ok")
            ),
            StreamerContext.Gqa::decode, StreamerContext.Gqa::encode
        )
    }

    @Test
    fun hqaFixture() {
        // Inventory (StreamerContext.Gqa.Hqa): 1 code INT32 (200 -> C8 01), 2 message STRING.
        val fixture = bytes(0x08, 0xC8, 0x01, 0x12, 0x02, 0x6F, 0x6B)
        check(
            fixture,
            StreamerContext.Gqa.Hqa(code = 200, message = "ok"),
            StreamerContext.Gqa.Hqa::decode, StreamerContext.Gqa.Hqa::encode
        )
    }

    @Test
    fun bufferedRangeFixture() {
        // Inventory: 1 format_id FormatId req; 2 start_time_ms, 3 duration_ms (INT64 req);
        // 4 start_segment_index, 5 end_segment_index (INT32 req); 6 time_range TimeRange;
        // 9 field9 Kob; 11 field11 YPa; 12 field12 YPa.
        // f1 len 5: FormatId{itag 137 -> 08 89 01; last_modified 5 -> 10 05}.
        // f2 0x10, 0 (present). f3 0x18; 10000 = 16 + 78*128 -> 90 4E. f4 0x20, 0. f5 0x28, 3.
        // f6 tag 0x32 len 7: TimeRange{0, 10, 1000} = 08 00 10 0A 18 E8 07.
        // f9 tag = 9<<3|2 = 0x4A len 8: Kob{ Pa{"v", 777} = 0A 01 76 10 89 06 } wrapped: 0A 06 ...
        //   (777 = 9 + 6*128 -> 89 06).
        // f11 tag = 11<<3|2 = 0x5A len 6: YPa{1,2,3}. f12 tag = 12<<3|2 = 0x62 len 2: YPa{field1=9}.
        val fixture = bytes(
            0x0A, 0x05, 0x08, 0x89, 0x01, 0x10, 0x05,
            0x10, 0x00, 0x18, 0x90, 0x4E, 0x20, 0x00, 0x28, 0x03,
            0x32, 0x07, 0x08, 0x00, 0x10, 0x0A, 0x18, 0xE8, 0x07,
            0x4A, 0x08, 0x0A, 0x06, 0x0A, 0x01, 0x76, 0x10, 0x89, 0x06,
            0x5A, 0x06, 0x08, 0x01, 0x10, 0x02, 0x18, 0x03,
            0x62, 0x02, 0x08, 0x09
        )
        check(
            fixture,
            BufferedRange(
                format_id = FormatId(itag = 137, last_modified = 5L),
                start_time_ms = 0L, duration_ms = 10000L,
                start_segment_index = 0, end_segment_index = 3,
                time_range = TimeRange(start = 0L, duration = 10L, timescale = 1000),
                field9 = Kob(EW = listOf(Kob.Pa(video_id = "v", lmt = 777L))),
                field11 = YPa(field1 = 1, field2 = 2, field3 = 3),
                field12 = YPa(field1 = 9)
            ),
            BufferedRange::decode, BufferedRange::encode
        )
    }

    @Test
    fun zpaFixture() {
        // Inventory: like BufferedRange but 4 field4 INT32 req, 5 sequence_number INT32 req.
        // FormatId{140} = 08 8C 01 (140 = 12 + 1*128). f12 tag 0x62 len 2: YPa{9}.
        val fixture = bytes(
            0x0A, 0x03, 0x08, 0x8C, 0x01, 0x10, 0x05, 0x18, 0x06,
            0x20, 0x07, 0x28, 0x08, 0x62, 0x02, 0x08, 0x09
        )
        check(
            fixture,
            Zpa(
                format_id = FormatId(itag = 140), start_time_ms = 5L, duration_ms = 6L,
                field4 = 7, sequence_number = 8, field12 = YPa(field1 = 9)
            ),
            Zpa::decode, Zpa::encode
        )
    }

    @Test
    fun pqaFixture() {
        // Inventory: 1 format_ids List<FormatId>; 2 ud List<Zpa>; 3 clip_id STRING.
        // FormatId{251} = 08 FB 01 (251 = 123 + 1*128).
        // Zpa entry len 13: 0A 03 (FormatId{137}) 10 00 18 01 20 00 28 00.
        val fixture = bytes(
            0x0A, 0x03, 0x08, 0x89, 0x01, 0x0A, 0x03, 0x08, 0xFB, 0x01,
            0x12, 0x0D, 0x0A, 0x03, 0x08, 0x89, 0x01, 0x10, 0x00, 0x18, 0x01, 0x20, 0x00, 0x28, 0x00,
            0x1A, 0x02, 0x63, 0x31
        )
        check(
            fixture,
            Pqa(
                format_ids = listOf(FormatId(itag = 137), FormatId(itag = 251)),
                ud = listOf(
                    Zpa(format_id = FormatId(itag = 137), start_time_ms = 0L, duration_ms = 1L, field4 = 0, sequence_number = 0)
                ),
                clip_id = "c1"
            ),
            Pqa::decode, Pqa::encode
        )
    }

    @Test
    fun loFixture() {
        // Inventory: 1 format_id; 2 Lj INT32; 3 sequence_number INT32; 4 field4 Lo.Field4; 5 MZ INT32.
        // f4 tag 0x22 len 6: Field4{1,2,3} = 08 01 10 02 18 03.
        val fixture = bytes(
            0x0A, 0x03, 0x08, 0x89, 0x01, 0x10, 0x0B, 0x18, 0x0C,
            0x22, 0x06, 0x08, 0x01, 0x10, 0x02, 0x18, 0x03, 0x28, 0x0D
        )
        check(
            fixture,
            Lo(
                format_id = FormatId(itag = 137), Lj = 11, sequence_number = 12,
                field4 = Lo.Field4(field1 = 1, field2 = 2, field3 = 3), MZ = 13
            ),
            Lo::decode, Lo::encode
        )
    }

    @Test
    fun loField4Fixture() {
        // Inventory (Lo.Field4): 1/2/3 field1/field2/field3 INT32.
        val fixture = bytes(0x08, 0x01, 0x10, 0x02, 0x18, 0x03)
        check(
            fixture,
            Lo.Field4(field1 = 1, field2 = 2, field3 = 3),
            Lo.Field4::decode, Lo.Field4::encode
        )
    }

    @Test
    fun oqaFixture() {
        // Inventory: 1 field1 List<String> repeated; 2 field2 BYTES; 3 field3 STRING;
        // 4 field4, 5 field5 INT32; 6 field6 STRING (tag = 6<<3|2 = 0x32).
        val fixture = bytes(
            0x0A, 0x01, 0x61, 0x0A, 0x01, 0x62, 0x12, 0x01, 0x01,
            0x1A, 0x01, 0x63, 0x20, 0x04, 0x28, 0x05, 0x32, 0x01, 0x64
        )
        check(
            fixture,
            OQa(field1 = listOf("a", "b"), field2 = bytes(0x01), field3 = "c", field4 = 4, field5 = 5, field6 = "d"),
            OQa::decode, OQa::encode
        )
    }

    @Test
    fun kobFixture() {
        // Inventory: 1 EW List<Kob.Pa> repeated. Pa: 1 video_id STRING, 2 lmt UINT64.
        // Pa{"v",777} len 6 = 0A 01 76 10 89 06; Pa{"w",888} len 6 = 0A 01 77 10 F8 06
        // (888 = 120 + 6*128 -> F8 06).
        val fixture = bytes(
            0x0A, 0x06, 0x0A, 0x01, 0x76, 0x10, 0x89, 0x06,
            0x0A, 0x06, 0x0A, 0x01, 0x77, 0x10, 0xF8, 0x06
        )
        check(
            fixture,
            Kob(EW = listOf(Kob.Pa(video_id = "v", lmt = 777L), Kob.Pa(video_id = "w", lmt = 888L))),
            Kob::decode, Kob::encode
        )
    }

    @Test
    fun kobPaFixture() {
        // Inventory (Kob.Pa): 1 video_id STRING, 2 lmt UINT64 (777 -> 89 06).
        val fixture = bytes(0x0A, 0x01, 0x76, 0x10, 0x89, 0x06)
        check(fixture, Kob.Pa(video_id = "v", lmt = 777L), Kob.Pa::decode, Kob.Pa::encode)
    }

    @Test
    fun ypaFixture() {
        // Inventory: 1/2/3 field1/field2/field3 INT32.
        val fixture = bytes(0x08, 0x01, 0x10, 0x02, 0x18, 0x03)
        check(fixture, YPa(field1 = 1, field2 = 2, field3 = 3), YPa::decode, YPa::encode)
    }

    @Test
    fun videoFormatCapabilityFixture() {
        // Inventory: 1 video_codec, 3 max_height, 4 max_width, 11 max_framerate,
        // 12 max_bitrate_bps (INT32), 15 is_10_bit_supported BOOL.
        // f3 tag 0x18; 1080 -> B8 08. f4 tag 0x20; 1920 -> 80 0F. f11 tag = 11<<3 = 0x58; 60.
        // f12 tag = 12<<3 = 0x60; 12000000 = 0 + 54*128 + 92*16384 + 5*2097152 -> 80 B6 DC 05.
        // f15 tag = 15<<3 = 0x78; 1.
        val fixture = bytes(
            0x08, 0x01, 0x18, 0xB8, 0x08, 0x20, 0x80, 0x0F, 0x58, 0x3C,
            0x60, 0x80, 0xB6, 0xDC, 0x05, 0x78, 0x01
        )
        check(
            fixture,
            MediaCapabilities.VideoFormatCapability(
                video_codec = 1, max_height = 1080, max_width = 1920, max_framerate = 60,
                max_bitrate_bps = 12_000_000, is_10_bit_supported = true
            ),
            MediaCapabilities.VideoFormatCapability::decode, MediaCapabilities.VideoFormatCapability::encode
        )
    }

    @Test
    fun audioFormatCapabilityFixture() {
        // Inventory: 1 audio_codec, 2 num_channels, 3 max_bitrate_bps, 6 spatial_capability_bitmask.
        // 256000 = 0 + 80*128 + 15*16384 -> 80 D0 0F. f6 tag = 6<<3 = 0x30.
        val fixture = bytes(0x08, 0x02, 0x10, 0x02, 0x18, 0x80, 0xD0, 0x0F, 0x30, 0x03)
        check(
            fixture,
            MediaCapabilities.AudioFormatCapability(
                audio_codec = 2, num_channels = 2, max_bitrate_bps = 256_000, spatial_capability_bitmask = 3
            ),
            MediaCapabilities.AudioFormatCapability::decode, MediaCapabilities.AudioFormatCapability::encode
        )
    }

    @Test
    fun mediaCapabilitiesFixture() {
        // Inventory: 1 video_format_capabilities, 2 audio_format_capabilities (repeated
        // messages), 5 hdr_mode_bitmask INT32 (tag 0x28). Inner bytes as in the two
        // standalone capability fixtures above (lens 17 and 10).
        val fixture = bytes(
            0x0A, 0x11, 0x08, 0x01, 0x18, 0xB8, 0x08, 0x20, 0x80, 0x0F, 0x58, 0x3C,
            0x60, 0x80, 0xB6, 0xDC, 0x05, 0x78, 0x01,
            0x12, 0x0A, 0x08, 0x02, 0x10, 0x02, 0x18, 0x80, 0xD0, 0x0F, 0x30, 0x03,
            0x28, 0x01
        )
        check(
            fixture,
            MediaCapabilities(
                video_format_capabilities = listOf(
                    MediaCapabilities.VideoFormatCapability(
                        video_codec = 1, max_height = 1080, max_width = 1920, max_framerate = 60,
                        max_bitrate_bps = 12_000_000, is_10_bit_supported = true
                    )
                ),
                audio_format_capabilities = listOf(
                    MediaCapabilities.AudioFormatCapability(
                        audio_codec = 2, num_channels = 2, max_bitrate_bps = 256_000,
                        spatial_capability_bitmask = 3
                    )
                ),
                hdr_mode_bitmask = 1
            ),
            MediaCapabilities::decode, MediaCapabilities::encode
        )
    }

    // ==================================================================
    // Onesie messages
    // ==================================================================

    @Test
    fun ustreamerFlagsFixture() {
        // Inventory: only 2 send_video_playback_config BOOL. Tag = 2<<3 = 0x10; 1.
        val fixture = bytes(0x10, 0x01)
        check(
            fixture,
            UstreamerFlags(send_video_playback_config = true),
            UstreamerFlags::decode, UstreamerFlags::encode
        )
    }

    @Test
    fun innertubeRequestFixture() {
        // Inventory: 1 context BYTES; 2 encrypted_onesie_innertube_request BYTES;
        // 5 encrypted_client_key, 6 iv, 7 hmac (BYTES); 9 reverse_proxy_config STRING;
        // 10 serialize_response_as_json BOOL; 13 enable_ad_placements_preroll BOOL;
        // 14 enable_compression BOOL; 15 ustreamer_flags message;
        // 16 unencrypted_onesie_innertube_request BYTES;
        // 17 use_jsonformatter_to_parse_player_response BOOL.
        // Tags: f5 = 5<<3|2 = 0x2A; f6 = 0x32; f7 = 0x3A; f9 = 9<<3|2 = 0x4A ("rpc");
        // f10 = 10<<3 = 0x50, 1; f13 = 13<<3 = 0x68, 0 (false, present);
        // f14 = 14<<3 = 0x70, 1; f15 = 15<<3|2 = 0x7A len 2 (UstreamerFlags = 10 01);
        // f16 tag varint = 16<<3|2 = 130 -> 82 01, len 1, 07;
        // f17 tag varint = 17<<3 = 136 -> 88 01, 0.
        val fixture = bytes(
            0x0A, 0x01, 0x01, 0x12, 0x02, 0x02, 0x03, 0x2A, 0x01, 0x04, 0x32, 0x01, 0x05,
            0x3A, 0x01, 0x06, 0x4A, 0x03, 0x72, 0x70, 0x63, 0x50, 0x01, 0x68, 0x00,
            0x70, 0x01, 0x7A, 0x02, 0x10, 0x01, 0x82, 0x01, 0x01, 0x07, 0x88, 0x01, 0x00
        )
        check(
            fixture,
            InnertubeRequest(
                context = bytes(0x01),
                encrypted_onesie_innertube_request = bytes(0x02, 0x03),
                encrypted_client_key = bytes(0x04), iv = bytes(0x05), hmac = bytes(0x06),
                reverse_proxy_config = "rpc", serialize_response_as_json = true,
                enable_ad_placements_preroll = false, enable_compression = true,
                ustreamer_flags = UstreamerFlags(send_video_playback_config = true),
                unencrypted_onesie_innertube_request = bytes(0x07),
                use_jsonformatter_to_parse_player_response = false
            ),
            InnertubeRequest::decode, InnertubeRequest::encode
        )
    }

    @Test
    fun onesieInnertubeRequestFixture() {
        // Inventory: 1 url STRING; 2 headers List<HttpHeader>; 3 body STRING;
        // 4 proxied_by_trusted_bandaid BOOL; 6 skip_response_encryption BOOL (tag 0x30).
        // f2 len 6: HttpHeader{"X","1"} = 0A 01 58 12 01 31. body "{}" = 7B 7D.
        val fixture = bytes(
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x75,
            0x12, 0x06, 0x0A, 0x01, 0x58, 0x12, 0x01, 0x31,
            0x1A, 0x02, 0x7B, 0x7D, 0x20, 0x01, 0x30, 0x00
        )
        check(
            fixture,
            OnesieInnertubeRequest(
                url = "https://u",
                headers = listOf(HttpHeader(name = "X", value = "1")),
                body = "{}", proxied_by_trusted_bandaid = true, skip_response_encryption = false
            ),
            OnesieInnertubeRequest::decode, OnesieInnertubeRequest::encode
        )
    }

    @Test
    fun cryptoParamsFixture() {
        // Inventory: 4 hmac BYTES, 5 iv BYTES, 6 compression_type enum. (No fields 1-3.)
        // f4 tag = 4<<3|2 = 0x22; f5 tag 0x2A; f6 tag 0x30, VAL_2 = 2.
        val fixture = bytes(0x22, 0x01, 0xAA, 0x2A, 0x02, 0xBB, 0xCC, 0x30, 0x02)
        check(
            fixture,
            CryptoParams(
                hmac = bytes(0xAA), iv = bytes(0xBB, 0xCC),
                compression_type = CryptoParamsCompressionType.VAL_2
            ),
            CryptoParams::decode, CryptoParams::encode
        )
    }

    @Test
    fun onesieHeaderFixture() {
        // Inventory: 1 type OnesieHeaderType; 2 video_id, 3 itag (STRING);
        // 4 crypto_params CryptoParams; 5 last_modified UINT64;
        // 7 expected_media_size_bytes INT64; 11 restricted_formats List<String>;
        // 15 xtags STRING; 18 sequence_number INT64; 23 field23 UnknownMessage1;
        // 34 field34 UnknownMessage2.
        // f1 0x08, MEDIA=1. f4 len 8: CryptoParams{hmac[01] -> 22 01 01; iv[02] -> 2A 01 02;
        //   VAL_1 -> 30 01}. f5 tag 0x28; 4242 = 18 + 33*128 -> 92 21.
        // f7 tag 0x38; 100000 -> A0 8D 06. f11 tag = 11<<3|2 = 0x5A, "140".
        // f15 tag = 15<<3|2 = 0x7A, "x". f18 tag varint = 18<<3 = 144 -> 90 01; 3.
        // f23 tag varint = 23<<3|2 = 186 -> BA 01, len 4: UnknownMessage1{2: "v2"} = 12 02 76 32.
        // f34 tag varint = 34<<3|2 = 274 -> 92 02, len 5: UnknownMessage2{"999"} = 0A 03 39 39 39.
        val fixture = bytes(
            0x08, 0x01, 0x12, 0x01, 0x76, 0x1A, 0x03, 0x31, 0x33, 0x37,
            0x22, 0x08, 0x22, 0x01, 0x01, 0x2A, 0x01, 0x02, 0x30, 0x01,
            0x28, 0x92, 0x21, 0x38, 0xA0, 0x8D, 0x06,
            0x5A, 0x03, 0x31, 0x34, 0x30, 0x7A, 0x01, 0x78, 0x90, 0x01, 0x03,
            0xBA, 0x01, 0x04, 0x12, 0x02, 0x76, 0x32,
            0x92, 0x02, 0x05, 0x0A, 0x03, 0x39, 0x39, 0x39
        )
        check(
            fixture,
            OnesieHeader(
                type = OnesieHeaderType.MEDIA, video_id = "v", itag = "137",
                crypto_params = CryptoParams(
                    hmac = bytes(0x01), iv = bytes(0x02),
                    compression_type = CryptoParamsCompressionType.VAL_1
                ),
                last_modified = 4242L, expected_media_size_bytes = 100000L,
                restricted_formats = listOf("140"), xtags = "x", sequence_number = 3L,
                field23 = OnesieHeader.UnknownMessage1(video_id = "v2"),
                field34 = OnesieHeader.UnknownMessage2(itag_denylist = listOf("999"))
            ),
            OnesieHeader::decode, OnesieHeader::encode
        )
    }

    @Test
    fun onesieHeaderUnknownMessage1Fixture() {
        // Inventory (OnesieHeader.UnknownMessage1): only 2 video_id STRING. Tag 0x12.
        val fixture = bytes(0x12, 0x02, 0x76, 0x32)
        check(
            fixture,
            OnesieHeader.UnknownMessage1(video_id = "v2"),
            OnesieHeader.UnknownMessage1::decode, OnesieHeader.UnknownMessage1::encode
        )
    }

    @Test
    fun onesieHeaderUnknownMessage2Fixture() {
        // Inventory (OnesieHeader.UnknownMessage2): 1 itag_denylist List<String> repeated.
        val fixture = bytes(0x0A, 0x03, 0x39, 0x39, 0x39, 0x0A, 0x03, 0x39, 0x39, 0x38)
        check(
            fixture,
            OnesieHeader.UnknownMessage2(itag_denylist = listOf("999", "998")),
            OnesieHeader.UnknownMessage2::decode, OnesieHeader.UnknownMessage2::encode
        )
    }

    @Test
    fun onesieInnertubeResponseFixture() {
        // Inventory: 1 onesie_proxy_status OnesieProxyStatus; 2 http_status INT32;
        // 3 headers List<HttpHeader>; 4 body BYTES.
        // OK=1. 200 -> C8 01. f3 len 9: HttpHeader{"X-R","ok"} = 0A 03 58 2D 52 12 02 6F 6B.
        val fixture = bytes(
            0x08, 0x01, 0x10, 0xC8, 0x01,
            0x1A, 0x09, 0x0A, 0x03, 0x58, 0x2D, 0x52, 0x12, 0x02, 0x6F, 0x6B,
            0x22, 0x01, 0x0A
        )
        check(
            fixture,
            OnesieInnertubeResponse(
                onesie_proxy_status = OnesieProxyStatus.OK, http_status = 200,
                headers = listOf(HttpHeader(name = "X-R", value = "ok")),
                body = bytes(0x0A)
            ),
            OnesieInnertubeResponse::decode, OnesieInnertubeResponse::encode
        )
    }

    @Test
    fun onesieRequestFixture() {
        // Inventory: 1 urls List<String>; 2 client_abr_state; 3 innertube_request;
        // 4 onesie_ustreamer_config BYTES; 5 max_vp9_height, 6 client_display_height INT32;
        // 10 streamer_context; 13 request_target enum; 14 buffered_ranges List<BufferedRange>;
        // 15 reload_playback_params.
        // f2 len 4: ClientAbrState{21 sticky_resolution=360} = A8 01 E8 02 (tag varint 168, 360 -> E8 02).
        // f3 len 3: InnertubeRequest{context [01]} = 0A 01 01.
        // f5 tag 0x28; 1080 -> B8 08. f6 tag 0x30; 1920 -> 80 0F.
        // f10 tag = 10<<3|2 = 0x52 len 3: StreamerContext{po_token [09]} = 12 01 09.
        // f13 tag = 13<<3 = 0x68; ENCRYPTED_PLAYER_SERVICE = 1.
        // f14 tag = 14<<3|2 = 0x72 len 12: BufferedRange{FormatId{18}, 0, 1, 0, 0} =
        //   0A 02 08 12 | 10 00 | 18 01 | 20 00 | 28 00.
        // f15 tag 0x7A len 4: ReloadPlaybackParams{"rt"} = 0A 02 72 74.
        val fixture = bytes(
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x61,
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x62,
            0x12, 0x04, 0xA8, 0x01, 0xE8, 0x02,
            0x1A, 0x03, 0x0A, 0x01, 0x01,
            0x22, 0x01, 0x08,
            0x28, 0xB8, 0x08, 0x30, 0x80, 0x0F,
            0x52, 0x03, 0x12, 0x01, 0x09,
            0x68, 0x01,
            0x72, 0x0C, 0x0A, 0x02, 0x08, 0x12, 0x10, 0x00, 0x18, 0x01, 0x20, 0x00, 0x28, 0x00,
            0x7A, 0x04, 0x0A, 0x02, 0x72, 0x74
        )
        check(
            fixture,
            OnesieRequest(
                urls = listOf("https://a", "https://b"),
                client_abr_state = ClientAbrState(sticky_resolution = 360),
                innertube_request = InnertubeRequest(context = bytes(0x01)),
                onesie_ustreamer_config = bytes(0x08),
                max_vp9_height = 1080, client_display_height = 1920,
                streamer_context = StreamerContext(po_token = bytes(0x09)),
                request_target = OnesieRequestTarget.ONESIE_REQUEST_TARGET_ENCRYPTED_PLAYER_SERVICE,
                buffered_ranges = listOf(
                    BufferedRange(
                        format_id = FormatId(itag = 18), start_time_ms = 0L, duration_ms = 1L,
                        start_segment_index = 0, end_segment_index = 0
                    )
                ),
                reload_playback_params = ReloadPlaybackParams(token = "rt")
            ),
            OnesieRequest::decode, OnesieRequest::encode
        )
    }

    // ==================================================================
    // Control messages (response side)
    // ==================================================================

    @Test
    fun playbackCookieFixture() {
        // Inventory: 1 field1, 2 field2 INT32; 7 video_fmt FormatId; 8 audio_fmt FormatId.
        // f7 tag = 7<<3|2 = 0x3A len 3 (FormatId{137}); f8 tag = 8<<3|2 = 0x42 len 3 (FormatId{251}).
        val fixture = bytes(
            0x08, 0x01, 0x10, 0x02,
            0x3A, 0x03, 0x08, 0x89, 0x01, 0x42, 0x03, 0x08, 0xFB, 0x01
        )
        check(
            fixture,
            PlaybackCookie(
                field1 = 1, field2 = 2,
                video_fmt = FormatId(itag = 137), audio_fmt = FormatId(itag = 251)
            ),
            PlaybackCookie::decode, PlaybackCookie::encode
        )
    }

    @Test
    fun reloadPlaybackParamsFixture() {
        // Inventory: 1 token STRING — the only field.
        val fixture = bytes(0x0A, 0x03, 0x74, 0x6F, 0x6B)
        check(fixture, ReloadPlaybackParams(token = "tok"), ReloadPlaybackParams::decode, ReloadPlaybackParams::encode)
    }

    @Test
    fun reloadPlaybackContextFixture() {
        // Inventory: 1 reload_playback_params ReloadPlaybackParams.
        // Inner len 6: ReloadPlaybackParams{"tok2"} = 0A 04 74 6F 6B 32.
        val fixture = bytes(0x0A, 0x06, 0x0A, 0x04, 0x74, 0x6F, 0x6B, 0x32)
        check(
            fixture,
            ReloadPlaybackContext(reload_playback_params = ReloadPlaybackParams(token = "tok2")),
            ReloadPlaybackContext::decode, ReloadPlaybackContext::encode
        )
    }

    @Test
    fun sabrContextSendingPolicyFixture() {
        // Inventory: 1 start_policy, 2 stop_policy, 3 discard_policy — all
        // List<Integer> repeated, encoded UNPACKED (one tag per element).
        val fixture = bytes(0x08, 0x01, 0x08, 0x02, 0x10, 0x03, 0x18, 0x04, 0x18, 0x05, 0x18, 0x06)
        check(
            fixture,
            SabrContextSendingPolicy(
                start_policy = listOf(1, 2), stop_policy = listOf(3), discard_policy = listOf(4, 5, 6)
            ),
            SabrContextSendingPolicy::decode, SabrContextSendingPolicy::encode
        )
    }

    @Test
    fun readaheadPolicyFixture() {
        // Inventory (PlaybackStartPolicy.ReadaheadPolicy): 1 min_bandwidth_bytes_per_sec,
        // 2 min_readahead_ms INT32. 1000 -> E8 07; 2000 -> D0 0F.
        val fixture = bytes(0x08, 0xE8, 0x07, 0x10, 0xD0, 0x0F)
        check(
            fixture,
            PlaybackStartPolicy.ReadaheadPolicy(min_bandwidth_bytes_per_sec = 1000, min_readahead_ms = 2000),
            PlaybackStartPolicy.ReadaheadPolicy::decode, PlaybackStartPolicy.ReadaheadPolicy::encode
        )
    }

    @Test
    fun playbackStartPolicyFixture() {
        // Inventory: 1 start_min_readahead_policy, 2 resume_min_readahead_policy.
        // Inner policies len 6 each: {1000,2000} = 08 E8 07 10 D0 0F;
        // {3000,4000} = 08 B8 17 10 A0 1F (3000 = 56 + 23*128; 4000 = 32 + 31*128).
        val fixture = bytes(
            0x0A, 0x06, 0x08, 0xE8, 0x07, 0x10, 0xD0, 0x0F,
            0x12, 0x06, 0x08, 0xB8, 0x17, 0x10, 0xA0, 0x1F
        )
        check(
            fixture,
            PlaybackStartPolicy(
                start_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy(
                    min_bandwidth_bytes_per_sec = 1000, min_readahead_ms = 2000
                ),
                resume_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy(
                    min_bandwidth_bytes_per_sec = 3000, min_readahead_ms = 4000
                )
            ),
            PlaybackStartPolicy::decode, PlaybackStartPolicy::encode
        )
    }

    @Test
    fun requestCancellationItemFixture() {
        // Inventory (RequestCancellationPolicy.Item): 1 fR, 2 NK, 3 minReadaheadMs INT32.
        // 4000 -> A0 1F.
        val fixture = bytes(0x08, 0x02, 0x10, 0x03, 0x18, 0xA0, 0x1F)
        check(
            fixture,
            RequestCancellationPolicy.Item(fR = 2, NK = 3, minReadaheadMs = 4000),
            RequestCancellationPolicy.Item::decode, RequestCancellationPolicy.Item::encode
        )
    }

    @Test
    fun requestCancellationPolicyFixture() {
        // Inventory: 1 N0 INT32; 2 items List<Item>; 3 jq INT32.
        // Item len 7 (see requestCancellationItemFixture).
        val fixture = bytes(
            0x08, 0x01,
            0x12, 0x07, 0x08, 0x02, 0x10, 0x03, 0x18, 0xA0, 0x1F,
            0x18, 0x05
        )
        check(
            fixture,
            RequestCancellationPolicy(
                N0 = 1,
                items = listOf(RequestCancellationPolicy.Item(fR = 2, NK = 3, minReadaheadMs = 4000)),
                jq = 5
            ),
            RequestCancellationPolicy::decode, RequestCancellationPolicy::encode
        )
    }

    @Test
    fun streamProtectionStatusFixture() {
        // Inventory: 1 status INT32, 2 field2 INT32.
        val fixture = bytes(0x08, 0x03, 0x10, 0x01)
        check(
            fixture,
            StreamProtectionStatus(status = 3, field2 = 1),
            StreamProtectionStatus::decode, StreamProtectionStatus::encode
        )
    }
}
