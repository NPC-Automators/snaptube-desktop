package com.snaptube.desktop

import com.snaptube.desktop.extractor.sabr.wire.AudioQuality
import com.snaptube.desktop.extractor.sabr.wire.BufferedRange
import com.snaptube.desktop.extractor.sabr.wire.ClientAbrState
import com.snaptube.desktop.extractor.sabr.wire.ClientFormFactor
import com.snaptube.desktop.extractor.sabr.wire.CryptoParams
import com.snaptube.desktop.extractor.sabr.wire.CryptoParamsCompressionType
import com.snaptube.desktop.extractor.sabr.wire.DataError
import com.snaptube.desktop.extractor.sabr.wire.DataParams
import com.snaptube.desktop.extractor.sabr.wire.DataSourceInfo
import com.snaptube.desktop.extractor.sabr.wire.EnabledTrackTypes
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.FormatInitializationMetadata
import com.snaptube.desktop.extractor.sabr.wire.HttpHeader
import com.snaptube.desktop.extractor.sabr.wire.IdentifierToken
import com.snaptube.desktop.extractor.sabr.wire.InnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.KeyValue
import com.snaptube.desktop.extractor.sabr.wire.KeyValuePair
import com.snaptube.desktop.extractor.sabr.wire.Kob
import com.snaptube.desktop.extractor.sabr.wire.Lo
import com.snaptube.desktop.extractor.sabr.wire.MediaCapabilities
import com.snaptube.desktop.extractor.sabr.wire.MediaHeader
import com.snaptube.desktop.extractor.sabr.wire.MediaHeaderCompression
import com.snaptube.desktop.extractor.sabr.wire.MediaPacket
import com.snaptube.desktop.extractor.sabr.wire.NetworkMeteredState
import com.snaptube.desktop.extractor.sabr.wire.NextRequestPolicy
import com.snaptube.desktop.extractor.sabr.wire.OQa
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeader
import com.snaptube.desktop.extractor.sabr.wire.OnesieHeaderType
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieInnertubeResponse
import com.snaptube.desktop.extractor.sabr.wire.OnesieProxyStatus
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequest
import com.snaptube.desktop.extractor.sabr.wire.OnesieRequestTarget
import com.snaptube.desktop.extractor.sabr.wire.PlaybackAuthorization
import com.snaptube.desktop.extractor.sabr.wire.PlaybackCookie
import com.snaptube.desktop.extractor.sabr.wire.PlaybackStartPolicy
import com.snaptube.desktop.extractor.sabr.wire.Pqa
import com.snaptube.desktop.extractor.sabr.wire.Range
import com.snaptube.desktop.extractor.sabr.wire.ReloadPlaybackContext
import com.snaptube.desktop.extractor.sabr.wire.ReloadPlaybackParams
import com.snaptube.desktop.extractor.sabr.wire.RequestCancellationPolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrContextSendingPolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdate
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdateScope
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdateWritePolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrError
import com.snaptube.desktop.extractor.sabr.wire.SabrRedirect
import com.snaptube.desktop.extractor.sabr.wire.SnackbarMessage
import com.snaptube.desktop.extractor.sabr.wire.StreamInfo
import com.snaptube.desktop.extractor.sabr.wire.StreamProtectionStatus
import com.snaptube.desktop.extractor.sabr.wire.StreamType
import com.snaptube.desktop.extractor.sabr.wire.StreamerContext
import com.snaptube.desktop.extractor.sabr.wire.TimeRange
import com.snaptube.desktop.extractor.sabr.wire.UmpVarint
import com.snaptube.desktop.extractor.sabr.wire.UstreamerFlags
import com.snaptube.desktop.extractor.sabr.wire.VideoPlaybackAbrRequest
import com.snaptube.desktop.extractor.sabr.wire.VideoQualitySetting
import com.snaptube.desktop.extractor.sabr.wire.YPa
import com.snaptube.desktop.extractor.sabr.wire.Zpa
import com.snaptube.desktop.extractor.sabr.wire.AuthorizedFormat
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K4a tests: UMP varint (EXTRACTOR-RE.md s7.1) + Square Wire codecs (s5.1).
 *
 * The hex fixtures in the fixture tests are HAND-BUILT from the wire
 * format (tag = field_number shl 3 or wire_type; varint = 7 bits/byte,
 * little-endian groups; length-delimited = varint length + raw bytes) -
 * each carries its derivation in a comment. They were NOT produced by
 * calling the encoder under test.
 */
class SabrWireCodecTests {

    /** Byte literals without per-byte .toByte() noise: values are Int hex, narrowed here. */
    private fun bytes(vararg v: Int): ByteArray = ByteArray(v.size) { v[it].toByte() }

    private fun <T> assertRoundTrip(message: T, encode: (T) -> ByteArray, decode: (ByteArray) -> T) {
        val encoded = encode(message)
        val decoded = decode(encoded)
        assertEquals(message, decoded)
        assertContentEquals(encoded, encode(decoded))
    }

    // ==================================================================
    // UmpVarint (s7.1)
    // ==================================================================

    @Test
    fun umpVarintOneByteBranch() {
        // b0 < 128: value is b0 itself.
        assertEquals(0 to 1, UmpVarint.decode(bytes(0x00)))
        assertEquals(5 to 1, UmpVarint.decode(bytes(0x05)))
        assertEquals(127 to 1, UmpVarint.decode(bytes(0x7F)))
        assertContentEquals(bytes(0x00), UmpVarint.encode(0))
        assertContentEquals(bytes(0x7F), UmpVarint.encode(127))
    }

    @Test
    fun umpVarintTwoByteBranch() {
        // value = (b0 and 63) + b1 * 64. 128 = 0 + 2*64 -> b0 = 128|0 = 0x80, b1 = 0x02.
        assertEquals(128 to 2, UmpVarint.decode(bytes(0x80, 0x02)))
        assertContentEquals(bytes(0x80, 0x02), UmpVarint.encode(128))
        // Max: 16383 = 63 + 255*64 -> b0 = 128|63 = 0xBF, b1 = 0xFF.
        assertEquals(16383 to 2, UmpVarint.decode(bytes(0xBF, 0xFF)))
        assertContentEquals(bytes(0xBF, 0xFF), UmpVarint.encode(16383))
        // Mid: 1000 = 40 + 15*64 -> b0 = 128|40 = 0xA8, b1 = 0x0F.
        assertEquals(1000 to 2, UmpVarint.decode(bytes(0xA8, 0x0F)))
        assertContentEquals(bytes(0xA8, 0x0F), UmpVarint.encode(1000))
    }

    @Test
    fun umpVarintThreeByteBranch() {
        // value = (b0 and 31) + b1 * 32 + b2 * 8192. 16384 = 0 + 0 + 2*8192 -> b0 = 192|0 = 0xC0, b1 = 0, b2 = 2.
        assertEquals(16384 to 3, UmpVarint.decode(bytes(0xC0, 0x00, 0x02)))
        assertContentEquals(bytes(0xC0, 0x00, 0x02), UmpVarint.encode(16384))
        // Max: 2097151 = 31 + 255*32 + 255*8192 -> b0 = 192|31 = 0xDF, b1 = b2 = 0xFF.
        assertEquals(2097151 to 3, UmpVarint.decode(bytes(0xDF, 0xFF, 0xFF)))
        assertContentEquals(bytes(0xDF, 0xFF, 0xFF), UmpVarint.encode(2097151))
    }

    @Test
    fun umpVarintFourByteBranch() {
        // value = (b0 and 15) + b1 * 16 + b2 * 4096 + b3 * 1048576.
        // 2097152 = 2 * 1048576 -> b0 = 224|0 = 0xE0, b1 = b2 = 0, b3 = 2.
        assertEquals(2097152 to 4, UmpVarint.decode(bytes(0xE0, 0x00, 0x00, 0x02)))
        assertContentEquals(bytes(0xE0, 0x00, 0x00, 0x02), UmpVarint.encode(2097152))
        // Max: 268435455 = 15 + 255*16 + 255*4096 + 255*1048576 -> b0 = 224|15 = 0xEF, rest 0xFF.
        assertEquals(268435455 to 4, UmpVarint.decode(bytes(0xEF, 0xFF, 0xFF, 0xFF)))
        assertContentEquals(bytes(0xEF, 0xFF, 0xFF, 0xFF), UmpVarint.encode(268435455))
    }

    @Test
    fun umpVarintFiveByteBranch() {
        // Big-endian shift loop over all 5 bytes with Int wrap: the lead
        // byte is shifted out of the 32-bit result, bytes 1..4 are the
        // value's big-endian pattern. 0xF0000000 as Int = -268435456.
        assertEquals(-268435456 to 5, UmpVarint.decode(bytes(0xF0, 0xF0, 0x00, 0x00, 0x00)))
        assertContentEquals(bytes(0xF0, 0xF0, 0x00, 0x00, 0x00), UmpVarint.encode(-268435456))
        // All-0xFF: loop yields 0xFFFFFFFF = -1. The decoder accepts any
        // lead byte >= 240 (here 0xFF); the encoder emits its canonical
        // 0xF0 lead for the same value.
        assertEquals(-1 to 5, UmpVarint.decode(bytes(0xFF, 0xFF, 0xFF, 0xFF, 0xFF)))
        assertContentEquals(bytes(0xF0, 0xFF, 0xFF, 0xFF, 0xFF), UmpVarint.encode(-1))
        assertEquals(-1 to 5, UmpVarint.decode(UmpVarint.encode(-1)))
    }

    @Test
    fun umpVarintEncoderRejectsUnrepresentableValues() {
        // (4-byte max, 5-byte floor): no branch can hold these (see UmpVarint docs).
        assertFailsWith<IllegalArgumentException> { UmpVarint.encode(268435456) }
        assertFailsWith<IllegalArgumentException> { UmpVarint.encode(Int.MAX_VALUE) }
        assertFailsWith<IllegalArgumentException> { UmpVarint.encode(-268435457) }
    }

    @Test
    fun umpVarintInsufficientBytesReturnsNull() {
        assertNull(UmpVarint.decode(byteArrayOf()))
        assertNull(UmpVarint.decode(bytes(0x80))) // 2-byte branch, 1 byte present
        assertNull(UmpVarint.decode(bytes(0xC0, 0x00))) // 3-byte branch, 2 present
        assertNull(UmpVarint.decode(bytes(0xE0, 0x00, 0x00))) // 4-byte branch, 3 present
        assertNull(UmpVarint.decode(bytes(0xF0, 0x01, 0x02, 0x03))) // 5-byte branch, 4 present
        assertNull(UmpVarint.decode(bytes(0x05), offset = 1)) // offset at end
    }

    @Test
    fun umpVarintDecodeHonoursOffset() {
        // Two junk bytes, then the 2-byte encoding of 128 (0x80, 0x02).
        assertEquals(128 to 2, UmpVarint.decode(bytes(0x09, 0x09, 0x80, 0x02), offset = 2))
    }

    @Test
    fun umpVarintRoundTripsAcrossBranches() {
        for (v in listOf(0, 1, 127, 128, 1000, 16383, 16384, 100_000, 2097151, 2097152, 268435455, -1, -268435456)) {
            val encoded = UmpVarint.encode(v)
            assertEquals(v to encoded.size, UmpVarint.decode(encoded), "round trip of $v")
        }
    }

    // ==================================================================
    // Hand-built fixtures (decode + byte-exact re-encode)
    // ==================================================================

    @Test
    fun formatIdFixture() {
        // field 1 (itag, varint): tag 0x08; 137 = 0x89 0x01 (137 = 9 + 1*128).
        // field 2 (last_modified, varint): tag 0x10; 123456789 =
        //   21 + 26*128 + 111*16384 + 58*2097152 -> 0x95 0x9A 0xEF 0x3A.
        // field 3 (xtags, string): tag 0x1A, len 2, "xt" = 0x78 0x74.
        val fixture = bytes(0x08, 0x89, 0x01, 0x10, 0x95, 0x9A, 0xEF, 0x3A, 0x1A, 0x02, 0x78, 0x74)
        val expected = FormatId(itag = 137, last_modified = 123456789L, xtags = "xt")
        val decoded = FormatId.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun mediaHeaderFixture() {
        // field 1 (header_id, varint): 0x08, 7.
        // field 2 (video_id, string): 0x12, len 6, "abc123".
        // field 3 (itag, varint): 0x18, 137 -> 0x89 0x01.
        // field 8 (is_init_seg, varint): tag = 8<<3 = 0x40, value 1.
        // field 9 (sequence_number, varint): tag = 9<<3 = 0x48, value 42 = 0x2A.
        // field 13 (format_id, message): tag = 13<<3|2 = 0x6A, len 3, FormatId{itag=137} = 08 89 01.
        // field 14 (content_length, varint): tag = 14<<3 = 0x70; 100000 = 32 + 13*128 + 6*16384 -> 0xA0 0x8D 0x06.
        val fixture = bytes(
            0x08, 0x07,
            0x12, 0x06, 0x61, 0x62, 0x63, 0x31, 0x32, 0x33,
            0x18, 0x89, 0x01,
            0x40, 0x01,
            0x48, 0x2A,
            0x6A, 0x03, 0x08, 0x89, 0x01,
            0x70, 0xA0, 0x8D, 0x06
        )
        val expected = MediaHeader(
            header_id = 7, video_id = "abc123", itag = 137,
            is_init_seg = true, sequence_number = 42L,
            format_id = FormatId(itag = 137), content_length = 100000L
        )
        val decoded = MediaHeader.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun sabrErrorFixture() {
        // field 1 (type, string): 0x0A, len 10, "test_error".
        // field 2 (code, varint): 0x10; 404 = 20 + 3*128 -> 0x94 0x03.
        val fixture = bytes(0x0A, 0x0A, 0x74, 0x65, 0x73, 0x74, 0x5F, 0x65, 0x72, 0x72, 0x6F, 0x72, 0x10, 0x94, 0x03)
        val expected = SabrError(type = "test_error", code = 404)
        val decoded = SabrError.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun sabrRedirectFixture() {
        // field 1 (url, string): 0x0A, len 21, "https://example.com/r".
        val fixture = bytes(
            0x0A, 0x15, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x65, 0x78, 0x61, 0x6D, 0x70,
            0x6C, 0x65, 0x2E, 0x63, 0x6F, 0x6D, 0x2F, 0x72
        )
        val expected = SabrRedirect(url = "https://example.com/r")
        val decoded = SabrRedirect.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun nextRequestPolicyFixture() {
        // field 1 (target_audio_readahead_ms): 0x08; 1000 = 104 + 7*128 -> 0xE8 0x07.
        // field 2 (target_video_readahead_ms): 0x10; 2000 = 80 + 15*128 -> 0xD0 0x0F.
        // field 4 (backoff_time_ms): tag = 4<<3 = 0x20; 500 = 116 + 3*128 -> 0xF4 0x03.
        // field 7 (playback_cookie, message): tag = 7<<3|2 = 0x3A, len 7:
        //   PlaybackCookie{ field1=3 -> 08 03; field 7 (video_fmt): tag 0x3A, len 3, FormatId{itag=137} = 08 89 01 }.
        // field 8 (video_id, string): tag = 8<<3|2 = 0x42, len 3, "vid".
        val fixture = bytes(
            0x08, 0xE8, 0x07,
            0x10, 0xD0, 0x0F,
            0x20, 0xF4, 0x03,
            0x3A, 0x07, 0x08, 0x03, 0x3A, 0x03, 0x08, 0x89, 0x01,
            0x42, 0x03, 0x76, 0x69, 0x64
        )
        val expected = NextRequestPolicy(
            target_audio_readahead_ms = 1000, target_video_readahead_ms = 2000,
            backoff_time_ms = 500,
            playback_cookie = PlaybackCookie(field1 = 3, video_fmt = FormatId(itag = 137)),
            video_id = "vid"
        )
        val decoded = NextRequestPolicy.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun videoPlaybackAbrRequestFixture() {
        // field 1 (client_abr_state, message): 0x0A, len 8:
        //   ClientAbrState{ field 21 (sticky_resolution): tag varint = 21<<3 = 168 -> 0xA8 0x01;
        //     720 = 80 + 5*128 -> 0xD0 0x05;
        //     field 28 (player_time_ms): tag = 28<<3 = 224 -> 0xE0 0x01;
        //     1500 = 92 + 11*128 -> 0xDC 0x0B }.
        // field 5 (video_playback_ustreamer_config, bytes): tag = 5<<3|2 = 0x2A, len 3, 01 02 03.
        // field 17 (selected_video_format_ids, message): tag varint = 17<<3|2 = 138 -> 0x8A 0x01,
        //   len 3, FormatId{itag=137} = 08 89 01.
        // (Fields are in ascending tag order: 1, 5, 17.)
        val fixture = bytes(
            0x0A, 0x08, 0xA8, 0x01, 0xD0, 0x05, 0xE0, 0x01, 0xDC, 0x0B,
            0x2A, 0x03, 0x01, 0x02, 0x03,
            0x8A, 0x01, 0x03, 0x08, 0x89, 0x01
        )
        val expected = VideoPlaybackAbrRequest(
            client_abr_state = ClientAbrState(sticky_resolution = 720, player_time_ms = 1500L),
            selected_video_format_ids = listOf(FormatId(itag = 137)),
            video_playback_ustreamer_config = bytes(0x01, 0x02, 0x03)
        )
        val decoded = VideoPlaybackAbrRequest.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun streamerContextFixture() {
        // field 1 (client_info, message): 0x0A, len 9:
        //   ClientInfo{ field 16 (client_name): tag = 16<<3 = 128 -> 0x80 0x01, value 1;
        //     field 17 (client_version, string): tag = 17<<3|2 = 138 -> 0x8A 0x01, len 3, "2.0" }.
        // field 2 (po_token, bytes): 0x12, len 1, 0xAA.
        // field 5 (sabr_contexts, message): tag = 5<<3|2 = 0x2A, len 6:
        //   SabrContext{ field 1 (type): 0x08, 3; field 2 (value, bytes): 0x12, len 2, 01 02 }.
        // field 6 (unsent_sabr_contexts, repeated int32, UNPACKED): tag = 6<<3 = 0x30, 7; 0x30, 9.
        val fixture = bytes(
            0x0A, 0x09, 0x80, 0x01, 0x01, 0x8A, 0x01, 0x03, 0x32, 0x2E, 0x30,
            0x12, 0x01, 0xAA,
            0x2A, 0x06, 0x08, 0x03, 0x12, 0x02, 0x01, 0x02,
            0x30, 0x07, 0x30, 0x09
        )
        val expected = StreamerContext(
            client_info = StreamerContext.ClientInfo(client_name = 1, client_version = "2.0"),
            po_token = bytes(0xAA),
            sabr_contexts = listOf(StreamerContext.SabrContext(type = 3, value = bytes(0x01, 0x02))),
            unsent_sabr_contexts = listOf(7, 9)
        )
        val decoded = StreamerContext.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun streamerContextPackedUnsentContextsDecode() {
        // Same field 6 but PACKED: tag = 6<<3|2 = 0x32, len 2, varints 7, 9.
        // The decoder accepts packed for repeated numeric fields even
        // though the encoder (like the original adapters) emits unpacked.
        val packed = bytes(0x32, 0x02, 0x07, 0x09)
        val decoded = StreamerContext.decode(packed)
        assertEquals(listOf(7, 9), decoded.unsent_sabr_contexts)
        // Re-encode is the unpacked form.
        assertContentEquals(bytes(0x30, 0x07, 0x30, 0x09), decoded.encode())
    }

    @Test
    fun sabrContextUpdateFixture() {
        // field 1 (type): 0x08, 5. field 2 (scope enum): 0x10, 1 = SABR_CONTEXT_SCOPE_PLAYBACK.
        // field 3 (value, bytes): 0x1A, len 2, 09 08. field 4 (send_by_default): 0x20, 1.
        // field 5 (write_policy enum): 0x28, 1 = SABR_CONTEXT_WRITE_POLICY_OVERWRITE.
        val fixture = bytes(0x08, 0x05, 0x10, 0x01, 0x1A, 0x02, 0x09, 0x08, 0x20, 0x01, 0x28, 0x01)
        val expected = SabrContextUpdate(
            type = 5, scope = SabrContextUpdateScope.SABR_CONTEXT_SCOPE_PLAYBACK,
            value = bytes(0x09, 0x08), send_by_default = true,
            write_policy = SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_OVERWRITE
        )
        val decoded = SabrContextUpdate.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun formatInitializationMetadataFixture() {
        // field 1 (video_id, string): 0x0A, len 4, "v123".
        // field 2 (format_id, message): 0x12, len 3, FormatId{itag=140} = 08 8C 01 (140 = 12 + 1*128).
        // field 5 (mime_type, string): tag = 5<<3|2 = 0x2A, len 9, "video/mp4".
        // field 6 (init_range, message): tag = 6<<3|2 = 0x32, len 4:
        //   Range{ field 3 (start): 0x18, 0; field 4 (end): 0x20, 99 = 0x63 }.
        // field 9 (duration_ms): tag = 9<<3 = 0x48; 60000 = 96 + 212*128... varint:
        //   60000 = 0b1110101001100000 -> groups 1100000, 1010100, 11 -> 0xE0 0xD4 0x03.
        val fixture = bytes(
            0x0A, 0x04, 0x76, 0x31, 0x32, 0x33,
            0x12, 0x03, 0x08, 0x8C, 0x01,
            0x2A, 0x09, 0x76, 0x69, 0x64, 0x65, 0x6F, 0x2F, 0x6D, 0x70, 0x34,
            0x32, 0x04, 0x18, 0x00, 0x20, 0x63,
            0x48, 0xE0, 0xD4, 0x03
        )
        val expected = FormatInitializationMetadata(
            video_id = "v123", format_id = FormatId(itag = 140), mime_type = "video/mp4",
            init_range = Range(start = 0, end = 99), duration_ms = 60000
        )
        val decoded = FormatInitializationMetadata.decode(fixture)
        assertEquals(expected, decoded)
        assertContentEquals(fixture, decoded.encode())
    }

    @Test
    fun unknownFieldsSurviveByteExact() {
        // FormatId{itag=137} (08 89 01), then two fields this schema does not know:
        // field 99 (varint): tag varint = 99<<3 = 792 = 24 + 6*128 -> 0x98 0x06, value 42 = 0x2A.
        // field 50 (length-delimited): tag = 50<<3|2 = 402 = 18 + 3*128 -> 0x92 0x03, len 2, "zz".
        val fixture = bytes(0x08, 0x89, 0x01, 0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A)
        val decoded = FormatId.decode(fixture)
        assertEquals(137, decoded.itag)
        assertContentEquals(bytes(0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A), decoded.unknownFields)
        // Byte-exact round trip: known fields first (ascending), unknown bytes appended verbatim.
        assertContentEquals(fixture, decoded.encode())
        // Equality mirrors Square Wire: unknownFields participate (by content).
        val expected = FormatId(itag = 137).apply {
            unknownFields = bytes(0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A)
        }
        assertEquals(expected, decoded)
    }

    @Test
    fun unknownEnumValueDecodesToNullAndIsPreserved() {
        // MediaHeader field 7 (compression enum): tag = 7<<3 = 0x38, value 99 (not a known Compression).
        // K7-A2 rule (SabrEnums.kt): unknown enum value -> null field, but
        // the raw bytes are PRESERVED via unknownFields (the original's
        // Square Wire behaviour) and re-emitted on encode. This test
        // replaces the pre-K7 "dropped" expectation, which enshrined
        // the proven-wrong behaviour.
        val decoded = MediaHeader.decode(bytes(0x38, 0x63))
        assertNull(decoded.compression)
        assertContentEquals(bytes(0x38, 0x63), decoded.unknownFields)
        assertContentEquals(bytes(0x38, 0x63), decoded.encode())
    }

    // ==================================================================
    // Round trips for every remaining message type
    // ==================================================================

    @Test
    fun commonMessagesRoundTrip() {
        assertRoundTrip(Range(legacy_start = 1, legacy_end = 2, start = 3, end = 4), Range::encode, Range::decode)
        assertRoundTrip(TimeRange(start = 1000L, duration = 2000L, timescale = 90000), TimeRange::encode, TimeRange::decode)
        assertRoundTrip(HttpHeader(name = "Accept", value = "application/vnd.yt-ump"), HttpHeader::encode, HttpHeader::decode)
        assertRoundTrip(KeyValuePair(key = "k", value = "v"), KeyValuePair::encode, KeyValuePair::decode)
        assertRoundTrip(
            KeyValue(key = "k", value = "v", binaryValue = bytes(0x01, 0xFE)),
            KeyValue::encode, KeyValue::decode
        )
        assertRoundTrip(IdentifierToken(request_number = 7, field5 = 9), IdentifierToken::encode, IdentifierToken::decode)
        assertRoundTrip(SnackbarMessage(content = 3), SnackbarMessage::encode, SnackbarMessage::decode)
        assertRoundTrip(
            PlaybackAuthorization(
                authorized_formats = listOf(
                    AuthorizedFormat(track_type = 1, is_hdr = true)
                ),
                sabr_license_constraint = bytes(0x0A, 0x0B)
            ),
            PlaybackAuthorization::encode, PlaybackAuthorization::decode
        )
    }

    @Test
    fun clientAbrStateRoundTrip() {
        // Exercises the schema's only SINT32 (last_manual_direction: -3 -> zigzag 5),
        // a FLOAT (playback_rate), enums, bytes and a nested message.
        val state = ClientAbrState(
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
            player_time_ms = 42_000L,
            time_since_last_seek = 1000L,
            data_saver_mode = true,
            network_metered_state = NetworkMeteredState.NETWORK_METERED_STATE_METERED,
            visibility = 1,
            playback_rate = 1.5f,
            elapsed_wall_time_ms = 999L,
            enabled_track_types_bitfield = EnabledTrackTypes.VIDEO_AND_AUDIO.value,
            drc_enabled = true,
            sabr_license_constraint = bytes(0x07, 0x07),
            audio_track_id = "en.3",
            playback_authorization = PlaybackAuthorization(
                authorized_formats = listOf(
                    AuthorizedFormat(track_type = 0, is_hdr = false)
                )
            )
        )
        assertRoundTrip(state, ClientAbrState::encode, ClientAbrState::decode)
        // Presence matters (PROTO_2): a set false / 0 must survive, an unset field must stay null.
        val decoded = ClientAbrState.decode(state.encode())
        assertEquals(false, decoded.client_viewport_is_flexible)
        assertNull(decoded.prefer_vp9)
    }

    @Test
    fun requestMessagesRoundTrip() {
        assertRoundTrip(
            BufferedRange(
                format_id = FormatId(itag = 137, last_modified = 5L),
                start_time_ms = 0L, duration_ms = 10000L,
                start_segment_index = 0, end_segment_index = 3,
                time_range = TimeRange(start = 0L, duration = 10L, timescale = 1000),
                field9 = Kob(EW = listOf(Kob.Pa(video_id = "v", lmt = 777L))),
                field11 = YPa(field1 = 1, field2 = 2, field3 = 3)
            ),
            BufferedRange::encode, BufferedRange::decode
        )
        assertRoundTrip(
            Zpa(
                format_id = FormatId(itag = 140), start_time_ms = 5L, duration_ms = 6L,
                field4 = 7, sequence_number = 8,
                field12 = YPa(field1 = 9)
            ),
            Zpa::encode, Zpa::decode
        )
        assertRoundTrip(
            Pqa(
                format_ids = listOf(FormatId(itag = 137), FormatId(itag = 251)),
                ud = listOf(Zpa(format_id = FormatId(itag = 137), start_time_ms = 0L, duration_ms = 1L, field4 = 0, sequence_number = 0)),
                clip_id = "clip1"
            ),
            Pqa::encode, Pqa::decode
        )
        assertRoundTrip(
            Lo(
                format_id = FormatId(itag = 137), Lj = 11, sequence_number = 12,
                field4 = Lo.Field4(field1 = 1, field2 = 2, field3 = 3), MZ = 13
            ),
            Lo::encode, Lo::decode
        )
        assertRoundTrip(
            OQa(
                field1 = listOf("a", "b"), field2 = bytes(0x01), field3 = "c",
                field4 = 4, field5 = 5, field6 = "d"
            ),
            OQa::encode, OQa::decode
        )
        assertRoundTrip(
            MediaCapabilities(
                video_format_capabilities = listOf(
                    MediaCapabilities.VideoFormatCapability(
                        video_codec = 1, max_height = 1080, max_width = 1920,
                        max_framerate = 60, max_bitrate_bps = 12_000_000, is_10_bit_supported = true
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
            MediaCapabilities::encode, MediaCapabilities::decode
        )
        assertRoundTrip(
            StreamerContext(
                client_info = StreamerContext.ClientInfo(
                    device_make = "Google", device_model = "Pixel", client_name = 1,
                    client_version = "2.0", os_name = "Android", os_version = "14",
                    screen_width_inches = 2.5f, screen_density_float = 2.625f,
                    utc_offset_minutes = 360L,
                    client_form_factor = ClientFormFactor.FORM_FACTOR_VAL1,
                    gl_device_info = StreamerContext.GLDeviceInfo(
                        gl_renderer = "Adreno", gl_es_version_major = 3, gl_es_version_minor = 2
                    )
                ),
                playback_cookie = bytes(0x01, 0x02),
                gp = bytes(0x03),
                sabr_contexts = listOf(StreamerContext.SabrContext(type = 1, value = bytes(0x09))),
                unsent_sabr_contexts = listOf(1, 2),
                field7 = "x",
                field8 = StreamerContext.Gqa(
                    field1 = bytes(0x05),
                    field2 = StreamerContext.Gqa.Hqa(code = 200, message = "ok")
                )
            ),
            StreamerContext::encode, StreamerContext::decode
        )
        assertRoundTrip(
            VideoPlaybackAbrRequest(
                client_abr_state = ClientAbrState(sticky_resolution = 360),
                selected_format_ids = listOf(FormatId(itag = 18)),
                buffered_ranges = listOf(
                    BufferedRange(
                        format_id = FormatId(itag = 18), start_time_ms = 0L, duration_ms = 5000L,
                        start_segment_index = 0, end_segment_index = 1
                    )
                ),
                lo = Lo(format_id = FormatId(itag = 18), sequence_number = 1),
                selected_audio_format_ids = listOf(FormatId(itag = 251)),
                streamer_context = StreamerContext(
                    client_info = StreamerContext.ClientInfo(client_name = 1, client_version = "2.0")
                ),
                field21 = OQa(field3 = "q"),
                field22 = 22, field23 = 23,
                field1000 = listOf(Pqa(clip_id = "c"))
            ),
            VideoPlaybackAbrRequest::encode, VideoPlaybackAbrRequest::decode
        )
    }

    @Test
    fun responseMessagesRoundTrip() {
        assertRoundTrip(
            PlaybackCookie(
                field1 = 1, field2 = 2,
                video_fmt = FormatId(itag = 137), audio_fmt = FormatId(itag = 251)
            ),
            PlaybackCookie::encode, PlaybackCookie::decode
        )
        assertRoundTrip(ReloadPlaybackParams(token = "tok"), ReloadPlaybackParams::encode, ReloadPlaybackParams::decode)
        assertRoundTrip(
            ReloadPlaybackContext(reload_playback_params = ReloadPlaybackParams(token = "tok2")),
            ReloadPlaybackContext::encode, ReloadPlaybackContext::decode
        )
        assertRoundTrip(
            SabrContextSendingPolicy(start_policy = listOf(1, 2), stop_policy = listOf(3), discard_policy = listOf(4, 5, 6)),
            SabrContextSendingPolicy::encode, SabrContextSendingPolicy::decode
        )
        assertRoundTrip(
            PlaybackStartPolicy(
                start_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy(
                    min_bandwidth_bytes_per_sec = 1000, min_readahead_ms = 2000
                ),
                resume_min_readahead_policy = PlaybackStartPolicy.ReadaheadPolicy(
                    min_bandwidth_bytes_per_sec = 3000, min_readahead_ms = 4000
                )
            ),
            PlaybackStartPolicy::encode, PlaybackStartPolicy::decode
        )
        assertRoundTrip(
            RequestCancellationPolicy(
                N0 = 1,
                items = listOf(RequestCancellationPolicy.Item(fR = 2, NK = 3, minReadaheadMs = 4000)),
                jq = 5
            ),
            RequestCancellationPolicy::encode, RequestCancellationPolicy::decode
        )
        assertRoundTrip(
            StreamProtectionStatus(status = 3, field2 = 1),
            StreamProtectionStatus::encode, StreamProtectionStatus::decode
        )
        assertRoundTrip(
            MediaHeader(
                header_id = 4000000000L.toInt(), video_id = "v", itag = 251, lmt = 123L,
                xtags = "x", start_data_range = 55L, compression = MediaHeaderCompression.GZIP,
                is_init_seg = false, sequence_number = 9L, field10 = 10L,
                start_ms = 11, duration_ms = 12, format_id = FormatId(itag = 251),
                content_length = 999L, time_range = TimeRange(start = 1L, duration = 2L, timescale = 3)
            ),
            MediaHeader::encode, MediaHeader::decode
        )
    }

    @Test
    fun sabrContextSendingPolicyPackedDecode() {
        // Packed form of start_policy = [1, 2]: tag = 1<<3|2 = 0x0A, len 2, varints 01 02.
        val decoded = SabrContextSendingPolicy.decode(bytes(0x0A, 0x02, 0x01, 0x02))
        assertEquals(listOf(1, 2), decoded.start_policy)
        assertTrue(decoded.stop_policy.isEmpty())
        // Encoder emits unpacked: 0x08 01 0x08 02.
        assertContentEquals(bytes(0x08, 0x01, 0x08, 0x02), decoded.encode())
    }

    @Test
    fun onesieMessagesRoundTrip() {
        assertRoundTrip(
            OnesieRequest(
                urls = listOf("https://example.com/watch"),
                client_abr_state = ClientAbrState(sticky_resolution = 720),
                innertube_request = InnertubeRequest(
                    context = bytes(0x01),
                    encrypted_onesie_innertube_request = bytes(0x02, 0x03),
                    encrypted_client_key = bytes(0x04), iv = bytes(0x05), hmac = bytes(0x06),
                    reverse_proxy_config = "rpc", serialize_response_as_json = true,
                    enable_ad_placements_preroll = false, enable_compression = true,
                    ustreamer_flags = UstreamerFlags(send_video_playback_config = true),
                    unencrypted_onesie_innertube_request = bytes(0x07),
                    use_jsonformatter_to_parse_player_response = false
                ),
                onesie_ustreamer_config = bytes(0x08),
                max_vp9_height = 1080, client_display_height = 1920,
                streamer_context = StreamerContext(po_token = bytes(0x09)),
                request_target = OnesieRequestTarget.ONESIE_REQUEST_TARGET_ENCRYPTED_PLAYER_SERVICE,
                buffered_ranges = listOf(
                    BufferedRange(
                        format_id = FormatId(itag = 137), start_time_ms = 0L, duration_ms = 1L,
                        start_segment_index = 0, end_segment_index = 0
                    )
                ),
                reload_playback_params = ReloadPlaybackParams(token = "rt")
            ),
            OnesieRequest::encode, OnesieRequest::decode
        )
        assertRoundTrip(
            OnesieInnertubeRequest(
                url = "https://www.youtube.com/youtubei/v1/player",
                headers = listOf(HttpHeader(name = "X-Test", value = "1")),
                body = "{}", proxied_by_trusted_bandaid = true, skip_response_encryption = false
            ),
            OnesieInnertubeRequest::encode, OnesieInnertubeRequest::decode
        )
        assertRoundTrip(
            OnesieHeader(
                type = OnesieHeaderType.MEDIA, video_id = "v", itag = "137",
                crypto_params = CryptoParams(
                    hmac = bytes(0x01), iv = bytes(0x02),
                    compression_type = CryptoParamsCompressionType.VAL_1
                ),
                last_modified = 4242L, expected_media_size_bytes = 100_000L,
                restricted_formats = listOf("140"), xtags = "x", sequence_number = 3L,
                field23 = OnesieHeader.UnknownMessage1(video_id = "v2"),
                field34 = OnesieHeader.UnknownMessage2(itag_denylist = listOf("999"))
            ),
            OnesieHeader::encode, OnesieHeader::decode
        )
        assertRoundTrip(
            OnesieInnertubeResponse(
                onesie_proxy_status = OnesieProxyStatus.OK, http_status = 200,
                headers = listOf(HttpHeader(name = "Content-Type", value = "application/x-protobuf")),
                body = bytes(0x0A, 0x0B)
            ),
            OnesieInnertubeResponse::encode, OnesieInnertubeResponse::decode
        )
        assertRoundTrip(
            UstreamerFlags(send_video_playback_config = false),
            UstreamerFlags::encode, UstreamerFlags::decode
        )
    }

    @Test
    fun dataMessagesRoundTrip() {
        assertRoundTrip(
            DataParams(
                url = "https://example.com/sabr", startPosition = 10L, endPosition = 20L,
                startTimeMs = 30L, length = 40L, timeoutMs = 5000,
                selectStreamTypes = listOf(StreamType.VIDEO, StreamType.AUDIO),
                headers = listOf(KeyValue(key = "h", value = "1")),
                options = listOf(KeyValue(key = "o", binaryValue = bytes(0x03))),
                requestMethod = "POST"
            ),
            DataParams::encode, DataParams::decode
        )
        assertRoundTrip(
            MediaPacket(
                streamType = StreamType.VIDEO, startTimeMs = 100L, durationMs = 200L,
                totalDurations = 300L, offset = 400L, sequenceNumber = 5,
                data = bytes(0x01, 0x02, 0x03)
            ),
            MediaPacket::encode, MediaPacket::decode
        )
        assertRoundTrip(
            DataSourceInfo(
                streamInfos = listOf(
                    StreamInfo(
                        streamId = "video", streamType = StreamType.VIDEO,
                        mineType = "video/mp4", quality = "720p", language = "en"
                    )
                ),
                contentLength = 12345L, timeMs = 60000L,
                metadata = listOf(KeyValue(key = "m", value = "n")),
                statusCode = 200
            ),
            DataSourceInfo::encode, DataSourceInfo::decode
        )
        assertRoundTrip(
            DataError(code = 404, message = "not found", details = "d"),
            DataError::encode, DataError::decode
        )
    }

    @Test
    fun emptyMessagesRoundTrip() {
        // An all-default message encodes to zero bytes and decodes back equal.
        assertContentEquals(byteArrayOf(), FormatId().encode())
        assertEquals(FormatId(), FormatId.decode(byteArrayOf()))
        assertEquals(ClientAbrState(), ClientAbrState.decode(ClientAbrState().encode()))
        assertEquals(VideoPlaybackAbrRequest(), VideoPlaybackAbrRequest.decode(byteArrayOf()))
    }

    // K7-A2: unknown enum values are PRESERVED through unknownFields
    // (the original's Square Wire behaviour, RE phase-3 E8) — the field
    // decodes to null but the raw bytes round-trip losslessly.
    @Test
    fun unknownEnumValueIsPreservedSingular() {
        // MediaPacket.streamType (field 1) with the unassigned value 99.
        val bytes = byteArrayOf(0x08, 0x63)
        val decoded = MediaPacket.decode(bytes)
        assertEquals(null, decoded.streamType)
        assertContentEquals(bytes, decoded.unknownFields)
        assertContentEquals(bytes, decoded.encode())
        // And a known value still decodes to its constant.
        val known = MediaPacket.decode(byteArrayOf(0x08, 0x01))
        assertEquals(StreamType.VIDEO, known.streamType)
    }

    @Test
    fun unknownEnumValueIsPreservedInAbrState() {
        // ClientAbrState.min_audio_quality (field 24, varint tag
        // 0xC0 0x01) with the unassigned value 99.
        val bytes = byteArrayOf(0xC0.toByte(), 0x01, 0x63)
        val decoded = ClientAbrState.decode(bytes)
        assertEquals(null, decoded.min_audio_quality)
        assertContentEquals(bytes, decoded.encode())
        assertEquals(decoded, ClientAbrState.decode(decoded.encode()))
    }

    @Test
    fun unknownEnumValuesArePreservedRepeated() {
        // DataParams.selectStreamTypes (field 7), unpacked form.
        val unpacked = byteArrayOf(0x38, 0x63)
        val decodedUnpacked = DataParams.decode(unpacked)
        assertEquals(emptyList(), decodedUnpacked.selectStreamTypes)
        assertContentEquals(unpacked, decodedUnpacked.encode())

        // Packed form: the unknown element is re-emitted as an unpacked
        // element in unknownFields (wire-equivalent), so the value
        // survives the round-trip.
        val packed = byteArrayOf(0x3A, 0x01, 0x63)
        val decodedPacked = DataParams.decode(packed)
        assertEquals(emptyList(), decodedPacked.selectStreamTypes)
        assertContentEquals(unpacked, decodedPacked.encode())
        assertEquals(decodedPacked, DataParams.decode(decodedPacked.encode()))

        // A known packed element still decodes to its constant.
        val knownPacked = DataParams.decode(byteArrayOf(0x3A, 0x01, 0x01))
        assertEquals(listOf(StreamType.VIDEO), knownPacked.selectStreamTypes)
    }
}
