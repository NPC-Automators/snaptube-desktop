//! Wave K4a — all 15 enums of the SABR schema (EXTRACTOR-RE.md s5.1/s5.2):
//! 9 top-level enums + 6 enums nested inside messages in the original
//! (marked per enum below). Numeric values and constant names are taken
//! from the decompiled Square Wire adapters, which are the ground truth
//! where s5.1 abbreviates them.
//!
//! UNKNOWN-VALUE RULE (applies to every enum here; K7-A2, aligned with
//! the original per RE phase-3 E8 — the original PRESERVES unknown enum
//! values): an unknown numeric value decodes to a null field, but its
//! raw tag+value bytes are written into the message's unknownFields
//! (exactly Square Wire's mechanism) and re-emitted on encode; an
//! unknown element of a repeated enum field is preserved the same way
//! (packed elements are re-emitted as unpacked elements, which is
//! wire-equivalent). Decode → encode is therefore lossless for unknown
//! enum values, as in the original.
//!
//! In Rust this rule surfaces as [`SabrEnum::from_value`] returning
//! `None` for an undeclared numeric value: the caller is responsible
//! for preserving the raw value in the message's unknown fields, exactly
//! as the Kotlin original does.

/// Common supertype so the wire writer can encode any schema enum.
///
/// Mirrors the Kotlin `SabrEnum` interface: `value()` is the numeric
/// value declared in the schema, and `from_value()` mirrors Kotlin's
/// `entries.firstOrNull { it.value == value }` companion lookup —
/// `None` for any value the enum does not declare.
pub trait SabrEnum: Copy + PartialEq + Eq {
    fn value(&self) -> i32;
    fn from_value(value: i32) -> Option<Self>
    where
        Self: Sized;
}

/// video_streaming/client_abr_state.proto leaf enum.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AudioQuality {
    AudioQualityUnknown = 0,
    AudioQualityUltralow = 5,
    AudioQualityLow = 10,
    AudioQualityMedium = 20,
    AudioQualityHigh = 30,
}

impl SabrEnum for AudioQuality {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::AudioQualityUnknown),
            5 => Some(Self::AudioQualityUltralow),
            10 => Some(Self::AudioQualityLow),
            20 => Some(Self::AudioQualityMedium),
            30 => Some(Self::AudioQualityHigh),
            _ => None,
        }
    }
}

/// Adapter constant names carry the NETWORK_METERED_STATE_ prefix (s5.1 abbreviates them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NetworkMeteredState {
    NetworkMeteredStateUnknown = 0,
    NetworkMeteredStateUnmetered = 1,
    NetworkMeteredStateMetered = 2,
}

impl SabrEnum for NetworkMeteredState {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::NetworkMeteredStateUnknown),
            1 => Some(Self::NetworkMeteredStateUnmetered),
            2 => Some(Self::NetworkMeteredStateMetered),
            _ => None,
        }
    }
}

/// Adapter constant names carry the VIDEO_QUALITY_SETTING_ prefix (s5.1 abbreviates them).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum VideoQualitySetting {
    VideoQualitySettingUnknown = 0,
    VideoQualitySettingHigherQuality = 1,
    VideoQualitySettingDataSaver = 2,
    VideoQualitySettingAdvancedMenu = 3,
}

impl SabrEnum for VideoQualitySetting {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::VideoQualitySettingUnknown),
            1 => Some(Self::VideoQualitySettingHigherQuality),
            2 => Some(Self::VideoQualitySettingDataSaver),
            3 => Some(Self::VideoQualitySettingAdvancedMenu),
            _ => None,
        }
    }
}

/// All 13 values, adapter names verbatim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaybackAudioRouteOutputType {
    PlaybackAudioRouteOutputTypeUnknown = 0,
    PlaybackAudioRouteOutputTypeLineOut = 1,
    PlaybackAudioRouteOutputTypeHeadphones = 2,
    PlaybackAudioRouteOutputTypeBluetoothA2dp = 3,
    PlaybackAudioRouteOutputTypeBuiltInReceiver = 4,
    PlaybackAudioRouteOutputTypeBuiltInSpeaker = 5,
    PlaybackAudioRouteOutputTypeHdmi = 6,
    PlaybackAudioRouteOutputTypeAirPlay = 7,
    PlaybackAudioRouteOutputTypeBluetoothLe = 8,
    PlaybackAudioRouteOutputTypeBluetoothHfp = 9,
    PlaybackAudioRouteOutputTypeUsbAudio = 10,
    PlaybackAudioRouteOutputTypeCarPlay = 11,
    PlaybackAudioRouteOutputTypeAndroidAudio = 12,
}

impl SabrEnum for PlaybackAudioRouteOutputType {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::PlaybackAudioRouteOutputTypeUnknown),
            1 => Some(Self::PlaybackAudioRouteOutputTypeLineOut),
            2 => Some(Self::PlaybackAudioRouteOutputTypeHeadphones),
            3 => Some(Self::PlaybackAudioRouteOutputTypeBluetoothA2dp),
            4 => Some(Self::PlaybackAudioRouteOutputTypeBuiltInReceiver),
            5 => Some(Self::PlaybackAudioRouteOutputTypeBuiltInSpeaker),
            6 => Some(Self::PlaybackAudioRouteOutputTypeHdmi),
            7 => Some(Self::PlaybackAudioRouteOutputTypeAirPlay),
            8 => Some(Self::PlaybackAudioRouteOutputTypeBluetoothLe),
            9 => Some(Self::PlaybackAudioRouteOutputTypeBluetoothHfp),
            10 => Some(Self::PlaybackAudioRouteOutputTypeUsbAudio),
            11 => Some(Self::PlaybackAudioRouteOutputTypeCarPlay),
            12 => Some(Self::PlaybackAudioRouteOutputTypeAndroidAudio),
            _ => None,
        }
    }
}

/// dywx/media_data.proto. Note: there is no 0 value - VIDEO starts at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum StreamType {
    Video = 1,
    Audio = 2,
    Text = 3,
}

impl SabrEnum for StreamType {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            1 => Some(Self::Video),
            2 => Some(Self::Audio),
            3 => Some(Self::Text),
            _ => None,
        }
    }
}

/// Note: there is no 0 value - SABR starts at 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProtocolType {
    Sabr = 1,
    Ump = 2,
    HttpStream = 3,
}

impl SabrEnum for ProtocolType {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            1 => Some(Self::Sabr),
            2 => Some(Self::Ump),
            3 => Some(Self::HttpStream),
            _ => None,
        }
    }
}

/// s5.2: the response stream mixes encrypted MEDIA, clear parts, a decryption-key part and an encrypted innertube part.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OnesieHeaderType {
    OnesiePlayerResponse = 0,
    Media = 1,
    MediaDecryptionKey = 2,
    ClearMedia = 3,
    ClearInitSegment = 4,
    Ack = 5,
    MediaStreamerHostname = 6,
    MediaSizeHint = 7,
    PlayerServiceResponsePushUrl = 8,
    LastHighPriorityHint = 9,
    StreamMetadata = 16,
    EncryptedInnertubeResponsePart = 25,
}

impl SabrEnum for OnesieHeaderType {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::OnesiePlayerResponse),
            1 => Some(Self::Media),
            2 => Some(Self::MediaDecryptionKey),
            3 => Some(Self::ClearMedia),
            4 => Some(Self::ClearInitSegment),
            5 => Some(Self::Ack),
            6 => Some(Self::MediaStreamerHostname),
            7 => Some(Self::MediaSizeHint),
            8 => Some(Self::PlayerServiceResponsePushUrl),
            9 => Some(Self::LastHighPriorityHint),
            16 => Some(Self::StreamMetadata),
            25 => Some(Self::EncryptedInnertubeResponsePart),
            _ => None,
        }
    }
}

/// s5.2: confirms a proxy performs decryption/decompression server-side.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OnesieProxyStatus {
    Unknown = 0,
    Ok = 1,
    DecryptionFailed = 2,
    ParsingFailed = 3,
    MissingXForwardedFor = 4,
    InvalidXForwardedFor = 5,
    InvalidContentType = 6,
    BackendError = 7,
    ClientError = 8,
    MissingCrypter = 9,
    ResponseJsonSerializationFailed = 10,
    DecompressionFailed = 11,
    JsonParsingFailed = 12,
    UnknownCompressionType = 13,
}

impl SabrEnum for OnesieProxyStatus {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Unknown),
            1 => Some(Self::Ok),
            2 => Some(Self::DecryptionFailed),
            3 => Some(Self::ParsingFailed),
            4 => Some(Self::MissingXForwardedFor),
            5 => Some(Self::InvalidXForwardedFor),
            6 => Some(Self::InvalidContentType),
            7 => Some(Self::BackendError),
            8 => Some(Self::ClientError),
            9 => Some(Self::MissingCrypter),
            10 => Some(Self::ResponseJsonSerializationFailed),
            11 => Some(Self::DecompressionFailed),
            12 => Some(Self::JsonParsingFailed),
            13 => Some(Self::UnknownCompressionType),
            _ => None,
        }
    }
}

/// Adapter constant names carry the ONESIE_REQUEST_TARGET_ prefix (s5.2 abbreviates values 1-4).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OnesieRequestTarget {
    OnesieRequestTargetUnknown = 0,
    OnesieRequestTargetEncryptedPlayerService = 1,
    OnesieRequestTargetEncryptedWatchServiceDeprecated = 2,
    OnesieRequestTargetEncryptedWatchService = 3,
    OnesieRequestTargetInnertubeEncryptedService = 4,
}

impl SabrEnum for OnesieRequestTarget {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::OnesieRequestTargetUnknown),
            1 => Some(Self::OnesieRequestTargetEncryptedPlayerService),
            2 => Some(Self::OnesieRequestTargetEncryptedWatchServiceDeprecated),
            3 => Some(Self::OnesieRequestTargetEncryptedWatchService),
            4 => Some(Self::OnesieRequestTargetInnertubeEncryptedService),
            _ => None,
        }
    }
}

/// Nested in ClientAbrState in the original; the enabled_track_types_bitfield carries these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum EnabledTrackTypes {
    VideoAndAudio = 0,
    AudioOnly = 1,
    VideoOnly = 2,
}

impl SabrEnum for EnabledTrackTypes {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::VideoAndAudio),
            1 => Some(Self::AudioOnly),
            2 => Some(Self::VideoOnly),
            _ => None,
        }
    }
}

/// Nested in StreamerContext.ClientInfo in the original.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClientFormFactor {
    UnknownFormFactor = 0,
    FormFactorVal1 = 1,
    FormFactorVal2 = 2,
}

impl SabrEnum for ClientFormFactor {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::UnknownFormFactor),
            1 => Some(Self::FormFactorVal1),
            2 => Some(Self::FormFactorVal2),
            _ => None,
        }
    }
}

/// Nested in MediaHeader in the original (Compression). VAL0/VAL1 names were already lost at source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MediaHeaderCompression {
    Val0 = 0,
    Val1 = 1,
    Gzip = 2,
}

impl SabrEnum for MediaHeaderCompression {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Val0),
            1 => Some(Self::Val1),
            2 => Some(Self::Gzip),
            _ => None,
        }
    }
}

/// Nested in CryptoParams in the original (CompressionType). VAL_0/VAL_1/VAL_2 names were already lost at source.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CryptoParamsCompressionType {
    Val0 = 0,
    Val1 = 1,
    Val2 = 2,
}

impl SabrEnum for CryptoParamsCompressionType {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::Val0),
            1 => Some(Self::Val1),
            2 => Some(Self::Val2),
            _ => None,
        }
    }
}

/// Nested in SabrContextUpdate in the original (Scope).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SabrContextUpdateScope {
    SabrContextScopeUnknown = 0,
    SabrContextScopePlayback = 1,
    SabrContextScopeRequest = 2,
    SabrContextScopeWatchEndpoint = 3,
    SabrContextScopeContentAds = 4,
}

impl SabrEnum for SabrContextUpdateScope {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::SabrContextScopeUnknown),
            1 => Some(Self::SabrContextScopePlayback),
            2 => Some(Self::SabrContextScopeRequest),
            3 => Some(Self::SabrContextScopeWatchEndpoint),
            4 => Some(Self::SabrContextScopeContentAds),
            _ => None,
        }
    }
}

/// Nested in SabrContextUpdate in the original (WritePolicy).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SabrContextUpdateWritePolicy {
    SabrContextWritePolicyUnspecified = 0,
    SabrContextWritePolicyOverwrite = 1,
    SabrContextWritePolicyKeepExisting = 2,
}

impl SabrEnum for SabrContextUpdateWritePolicy {
    fn value(&self) -> i32 {
        *self as i32
    }

    fn from_value(value: i32) -> Option<Self> {
        match value {
            0 => Some(Self::SabrContextWritePolicyUnspecified),
            1 => Some(Self::SabrContextWritePolicyOverwrite),
            2 => Some(Self::SabrContextWritePolicyKeepExisting),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round-trips every declared value of `T` through `value()` /
    /// `from_value()` and asserts an undeclared value maps to `None`.
    fn assert_round_trip<T: SabrEnum + std::fmt::Debug>(declared: &[(T, i32)], undeclared: &[i32]) {
        for (variant, expected) in declared {
            assert_eq!(variant.value(), *expected);
            assert_eq!(T::from_value(*expected), Some(*variant));
        }
        for value in undeclared {
            assert_eq!(T::from_value(*value), None);
        }
    }

    #[test]
    fn audio_quality_round_trip() {
        assert_round_trip(
            &[
                (AudioQuality::AudioQualityUnknown, 0),
                (AudioQuality::AudioQualityUltralow, 5),
                (AudioQuality::AudioQualityLow, 10),
                (AudioQuality::AudioQualityMedium, 20),
                (AudioQuality::AudioQualityHigh, 30),
            ],
            &[999, 1],
        );
    }

    #[test]
    fn network_metered_state_round_trip() {
        assert_round_trip(
            &[
                (NetworkMeteredState::NetworkMeteredStateUnknown, 0),
                (NetworkMeteredState::NetworkMeteredStateUnmetered, 1),
                (NetworkMeteredState::NetworkMeteredStateMetered, 2),
            ],
            &[999],
        );
    }

    #[test]
    fn video_quality_setting_round_trip() {
        assert_round_trip(
            &[
                (VideoQualitySetting::VideoQualitySettingUnknown, 0),
                (VideoQualitySetting::VideoQualitySettingHigherQuality, 1),
                (VideoQualitySetting::VideoQualitySettingDataSaver, 2),
                (VideoQualitySetting::VideoQualitySettingAdvancedMenu, 3),
            ],
            &[999],
        );
    }

    #[test]
    fn playback_audio_route_output_type_round_trip() {
        assert_round_trip(
            &[
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeUnknown,
                    0,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeLineOut,
                    1,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeHeadphones,
                    2,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBluetoothA2dp,
                    3,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBuiltInReceiver,
                    4,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBuiltInSpeaker,
                    5,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeHdmi,
                    6,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeAirPlay,
                    7,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBluetoothLe,
                    8,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBluetoothHfp,
                    9,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeUsbAudio,
                    10,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeCarPlay,
                    11,
                ),
                (
                    PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeAndroidAudio,
                    12,
                ),
            ],
            &[999],
        );
    }

    #[test]
    fn stream_type_round_trip() {
        // No 0 value in the Kotlin original: VIDEO starts at 1.
        assert_round_trip(
            &[
                (StreamType::Video, 1),
                (StreamType::Audio, 2),
                (StreamType::Text, 3),
            ],
            &[999, 0],
        );
    }

    #[test]
    fn protocol_type_round_trip() {
        // No 0 value in the Kotlin original: SABR starts at 1.
        assert_round_trip(
            &[
                (ProtocolType::Sabr, 1),
                (ProtocolType::Ump, 2),
                (ProtocolType::HttpStream, 3),
            ],
            &[999, 0],
        );
    }

    #[test]
    fn onesie_header_type_round_trip() {
        assert_round_trip(
            &[
                (OnesieHeaderType::OnesiePlayerResponse, 0),
                (OnesieHeaderType::Media, 1),
                (OnesieHeaderType::MediaDecryptionKey, 2),
                (OnesieHeaderType::ClearMedia, 3),
                (OnesieHeaderType::ClearInitSegment, 4),
                (OnesieHeaderType::Ack, 5),
                (OnesieHeaderType::MediaStreamerHostname, 6),
                (OnesieHeaderType::MediaSizeHint, 7),
                (OnesieHeaderType::PlayerServiceResponsePushUrl, 8),
                (OnesieHeaderType::LastHighPriorityHint, 9),
                (OnesieHeaderType::StreamMetadata, 16),
                (OnesieHeaderType::EncryptedInnertubeResponsePart, 25),
            ],
            &[999, 10],
        );
    }

    #[test]
    fn onesie_proxy_status_round_trip() {
        assert_round_trip(
            &[
                (OnesieProxyStatus::Unknown, 0),
                (OnesieProxyStatus::Ok, 1),
                (OnesieProxyStatus::DecryptionFailed, 2),
                (OnesieProxyStatus::ParsingFailed, 3),
                (OnesieProxyStatus::MissingXForwardedFor, 4),
                (OnesieProxyStatus::InvalidXForwardedFor, 5),
                (OnesieProxyStatus::InvalidContentType, 6),
                (OnesieProxyStatus::BackendError, 7),
                (OnesieProxyStatus::ClientError, 8),
                (OnesieProxyStatus::MissingCrypter, 9),
                (OnesieProxyStatus::ResponseJsonSerializationFailed, 10),
                (OnesieProxyStatus::DecompressionFailed, 11),
                (OnesieProxyStatus::JsonParsingFailed, 12),
                (OnesieProxyStatus::UnknownCompressionType, 13),
            ],
            &[999],
        );
    }

    #[test]
    fn onesie_request_target_round_trip() {
        assert_round_trip(
            &[
                (OnesieRequestTarget::OnesieRequestTargetUnknown, 0),
                (
                    OnesieRequestTarget::OnesieRequestTargetEncryptedPlayerService,
                    1,
                ),
                (
                    OnesieRequestTarget::OnesieRequestTargetEncryptedWatchServiceDeprecated,
                    2,
                ),
                (
                    OnesieRequestTarget::OnesieRequestTargetEncryptedWatchService,
                    3,
                ),
                (
                    OnesieRequestTarget::OnesieRequestTargetInnertubeEncryptedService,
                    4,
                ),
            ],
            &[999],
        );
    }

    #[test]
    fn enabled_track_types_round_trip() {
        assert_round_trip(
            &[
                (EnabledTrackTypes::VideoAndAudio, 0),
                (EnabledTrackTypes::AudioOnly, 1),
                (EnabledTrackTypes::VideoOnly, 2),
            ],
            &[999],
        );
    }

    #[test]
    fn client_form_factor_round_trip() {
        assert_round_trip(
            &[
                (ClientFormFactor::UnknownFormFactor, 0),
                (ClientFormFactor::FormFactorVal1, 1),
                (ClientFormFactor::FormFactorVal2, 2),
            ],
            &[999],
        );
    }

    #[test]
    fn media_header_compression_round_trip() {
        assert_round_trip(
            &[
                (MediaHeaderCompression::Val0, 0),
                (MediaHeaderCompression::Val1, 1),
                (MediaHeaderCompression::Gzip, 2),
            ],
            &[999],
        );
    }

    #[test]
    fn crypto_params_compression_type_round_trip() {
        assert_round_trip(
            &[
                (CryptoParamsCompressionType::Val0, 0),
                (CryptoParamsCompressionType::Val1, 1),
                (CryptoParamsCompressionType::Val2, 2),
            ],
            &[999],
        );
    }

    #[test]
    fn sabr_context_update_scope_round_trip() {
        assert_round_trip(
            &[
                (SabrContextUpdateScope::SabrContextScopeUnknown, 0),
                (SabrContextUpdateScope::SabrContextScopePlayback, 1),
                (SabrContextUpdateScope::SabrContextScopeRequest, 2),
                (SabrContextUpdateScope::SabrContextScopeWatchEndpoint, 3),
                (SabrContextUpdateScope::SabrContextScopeContentAds, 4),
            ],
            &[999],
        );
    }

    #[test]
    fn sabr_context_update_write_policy_round_trip() {
        assert_round_trip(
            &[
                (
                    SabrContextUpdateWritePolicy::SabrContextWritePolicyUnspecified,
                    0,
                ),
                (
                    SabrContextUpdateWritePolicy::SabrContextWritePolicyOverwrite,
                    1,
                ),
                (
                    SabrContextUpdateWritePolicy::SabrContextWritePolicyKeepExisting,
                    2,
                ),
            ],
            &[999],
        );
    }
}
