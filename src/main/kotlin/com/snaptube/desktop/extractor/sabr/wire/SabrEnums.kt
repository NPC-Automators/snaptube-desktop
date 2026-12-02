package com.snaptube.desktop.extractor.sabr.wire

/**
 * Wave K4a - all 15 enums of the SABR schema (EXTRACTOR-RE.md s5.1/s5.2):
 * 9 top-level enums + 6 enums nested inside messages in the original
 * (marked per enum below). Numeric values and constant names are taken
 * from the decompiled Square Wire adapters, which are the ground truth
 * where s5.1 abbreviates them.
 *
 * UNKNOWN-VALUE RULE (applies to every enum here): Square Wire keeps an
 * unrecognised enum value as a null enum constant while retaining the
 * numeric value only inside the raw unknown-fields stream in some code
 * paths; this codec takes the simpler documented route - an unknown
 * numeric value decodes to a null field (the value is NOT preserved and
 * the field is dropped on re-encode). For repeated enum fields the
 * unknown element is skipped. This is a deliberate, documented
 * divergence risk: if a future server introduces a new enum value, this
 * codec loses that one field instead of failing the whole message.
 */

/** Common supertype so [WireWriter.writeEnum] can encode any schema enum. */
interface SabrEnum {
    val value: Int
}

/** video_streaming/client_abr_state.proto leaf enum. */
enum class AudioQuality(override val value: Int) : SabrEnum {
    AUDIO_QUALITY_UNKNOWN(0),
    AUDIO_QUALITY_ULTRALOW(5),
    AUDIO_QUALITY_LOW(10),
    AUDIO_QUALITY_MEDIUM(20),
    AUDIO_QUALITY_HIGH(30);

    companion object {
        fun fromValue(value: Int): AudioQuality? = entries.firstOrNull { it.value == value }
    }
}

/** Adapter constant names carry the NETWORK_METERED_STATE_ prefix (s5.1 abbreviates them). */
enum class NetworkMeteredState(override val value: Int) : SabrEnum {
    NETWORK_METERED_STATE_UNKNOWN(0),
    NETWORK_METERED_STATE_UNMETERED(1),
    NETWORK_METERED_STATE_METERED(2);

    companion object {
        fun fromValue(value: Int): NetworkMeteredState? = entries.firstOrNull { it.value == value }
    }
}

/** Adapter constant names carry the VIDEO_QUALITY_SETTING_ prefix (s5.1 abbreviates them). */
enum class VideoQualitySetting(override val value: Int) : SabrEnum {
    VIDEO_QUALITY_SETTING_UNKNOWN(0),
    VIDEO_QUALITY_SETTING_HIGHER_QUALITY(1),
    VIDEO_QUALITY_SETTING_DATA_SAVER(2),
    VIDEO_QUALITY_SETTING_ADVANCED_MENU(3);

    companion object {
        fun fromValue(value: Int): VideoQualitySetting? = entries.firstOrNull { it.value == value }
    }
}

/** All 13 values, adapter names verbatim. */
enum class PlaybackAudioRouteOutputType(override val value: Int) : SabrEnum {
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_UNKNOWN(0),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_LINE_OUT(1),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_HEADPHONES(2),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BLUETOOTH_A2DP(3),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BUILT_IN_RECEIVER(4),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BUILT_IN_SPEAKER(5),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_HDMI(6),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_AIR_PLAY(7),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BLUETOOTH_LE(8),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_BLUETOOTH_HFP(9),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_USB_AUDIO(10),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_CAR_PLAY(11),
    PLAYBACK_AUDIO_ROUTE_OUTPUT_TYPE_ANDROID_AUDIO(12);

    companion object {
        fun fromValue(value: Int): PlaybackAudioRouteOutputType? = entries.firstOrNull { it.value == value }
    }
}

/** dywx/media_data.proto. Note: there is no 0 value - VIDEO starts at 1. */
enum class StreamType(override val value: Int) : SabrEnum {
    VIDEO(1),
    AUDIO(2),
    TEXT(3);

    companion object {
        fun fromValue(value: Int): StreamType? = entries.firstOrNull { it.value == value }
    }
}

/** Note: there is no 0 value - SABR starts at 1. */
enum class ProtocolType(override val value: Int) : SabrEnum {
    SABR(1),
    UMP(2),
    HTTP_STREAM(3);

    companion object {
        fun fromValue(value: Int): ProtocolType? = entries.firstOrNull { it.value == value }
    }
}

/** s5.2: the response stream mixes encrypted MEDIA, clear parts, a decryption-key part and an encrypted innertube part. */
enum class OnesieHeaderType(override val value: Int) : SabrEnum {
    ONESIE_PLAYER_RESPONSE(0),
    MEDIA(1),
    MEDIA_DECRYPTION_KEY(2),
    CLEAR_MEDIA(3),
    CLEAR_INIT_SEGMENT(4),
    ACK(5),
    MEDIA_STREAMER_HOSTNAME(6),
    MEDIA_SIZE_HINT(7),
    PLAYER_SERVICE_RESPONSE_PUSH_URL(8),
    LAST_HIGH_PRIORITY_HINT(9),
    STREAM_METADATA(16),
    ENCRYPTED_INNERTUBE_RESPONSE_PART(25);

    companion object {
        fun fromValue(value: Int): OnesieHeaderType? = entries.firstOrNull { it.value == value }
    }
}

/** s5.2: confirms a proxy performs decryption/decompression server-side. */
enum class OnesieProxyStatus(override val value: Int) : SabrEnum {
    UNKNOWN(0),
    OK(1),
    DECRYPTION_FAILED(2),
    PARSING_FAILED(3),
    MISSING_X_FORWARDED_FOR(4),
    INVALID_X_FORWARDED_FOR(5),
    INVALID_CONTENT_TYPE(6),
    BACKEND_ERROR(7),
    CLIENT_ERROR(8),
    MISSING_CRYPTER(9),
    RESPONSE_JSON_SERIALIZATION_FAILED(10),
    DECOMPRESSION_FAILED(11),
    JSON_PARSING_FAILED(12),
    UNKNOWN_COMPRESSION_TYPE(13);

    companion object {
        fun fromValue(value: Int): OnesieProxyStatus? = entries.firstOrNull { it.value == value }
    }
}

/** Adapter constant names carry the ONESIE_REQUEST_TARGET_ prefix (s5.2 abbreviates values 1-4). */
enum class OnesieRequestTarget(override val value: Int) : SabrEnum {
    ONESIE_REQUEST_TARGET_UNKNOWN(0),
    ONESIE_REQUEST_TARGET_ENCRYPTED_PLAYER_SERVICE(1),
    ONESIE_REQUEST_TARGET_ENCRYPTED_WATCH_SERVICE_DEPRECATED(2),
    ONESIE_REQUEST_TARGET_ENCRYPTED_WATCH_SERVICE(3),
    ONESIE_REQUEST_TARGET_INNERTUBE_ENCRYPTED_SERVICE(4);

    companion object {
        fun fromValue(value: Int): OnesieRequestTarget? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in ClientAbrState in the original; the enabled_track_types_bitfield carries these values. */
enum class EnabledTrackTypes(override val value: Int) : SabrEnum {
    VIDEO_AND_AUDIO(0),
    AUDIO_ONLY(1),
    VIDEO_ONLY(2);

    companion object {
        fun fromValue(value: Int): EnabledTrackTypes? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in StreamerContext.ClientInfo in the original. */
enum class ClientFormFactor(override val value: Int) : SabrEnum {
    UNKNOWN_FORM_FACTOR(0),
    FORM_FACTOR_VAL1(1),
    FORM_FACTOR_VAL2(2);

    companion object {
        fun fromValue(value: Int): ClientFormFactor? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in MediaHeader in the original (Compression). VAL0/VAL1 names were already lost at source. */
enum class MediaHeaderCompression(override val value: Int) : SabrEnum {
    VAL0(0),
    VAL1(1),
    GZIP(2);

    companion object {
        fun fromValue(value: Int): MediaHeaderCompression? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in CryptoParams in the original (CompressionType). VAL_0/VAL_1/VAL_2 names were already lost at source. */
enum class CryptoParamsCompressionType(override val value: Int) : SabrEnum {
    VAL_0(0),
    VAL_1(1),
    VAL_2(2);

    companion object {
        fun fromValue(value: Int): CryptoParamsCompressionType? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in SabrContextUpdate in the original (Scope). */
enum class SabrContextUpdateScope(override val value: Int) : SabrEnum {
    SABR_CONTEXT_SCOPE_UNKNOWN(0),
    SABR_CONTEXT_SCOPE_PLAYBACK(1),
    SABR_CONTEXT_SCOPE_REQUEST(2),
    SABR_CONTEXT_SCOPE_WATCH_ENDPOINT(3),
    SABR_CONTEXT_SCOPE_CONTENT_ADS(4);

    companion object {
        fun fromValue(value: Int): SabrContextUpdateScope? = entries.firstOrNull { it.value == value }
    }
}

/** Nested in SabrContextUpdate in the original (WritePolicy). */
enum class SabrContextUpdateWritePolicy(override val value: Int) : SabrEnum {
    SABR_CONTEXT_WRITE_POLICY_UNSPECIFIED(0),
    SABR_CONTEXT_WRITE_POLICY_OVERWRITE(1),
    SABR_CONTEXT_WRITE_POLICY_KEEP_EXISTING(2);

    companion object {
        fun fromValue(value: Int): SabrContextUpdateWritePolicy? = entries.firstOrNull { it.value == value }
    }
}
