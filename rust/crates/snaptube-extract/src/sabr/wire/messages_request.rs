//! Port of `SabrMessagesRequest.kt` (Wave K4a) - hand-written Square Wire
//! codecs for the SABR "request" proto messages:
//! `VideoPlaybackAbrRequest`, `ClientAbrState`, `StreamerContext` and
//! friends.
//!
//! Rules that apply to every message in this module (mirroring the Kotlin
//! source):
//!
//!  - PROTO_2 semantics: every singular field is an `Option` so presence is
//!    preserved; encode omits `None` fields. Repeated fields default to an
//!    empty list.
//!  - Unknown fields are preserved verbatim in `unknown_fields` (raw tag +
//!    value bytes) and appended on encode, mirroring Square Wire, so a
//!    decode -> encode round trip is byte-exact for data this codec does
//!    not model.
//!  - Unknown ENUM values decode to `None` but are PRESERVED via
//!    `unknown_fields` (K7-A2).
//!  - Repeated numeric fields are encoded unpacked and decoded from BOTH
//!    unpacked and packed forms.
//!  - Fields are encoded in ascending tag order, as the Square Wire
//!    adapters do.

use super::codec::{WireReader, WireResult, WireWriter};
use super::enums::{
    AudioQuality, ClientFormFactor, NetworkMeteredState, PlaybackAudioRouteOutputType, SabrEnum,
    VideoQualitySetting,
};
use super::messages_common::{FormatId, PlaybackAuthorization, TimeRange};

/// Zigzag decode for SINT32 from a raw varint value (Kotlin
/// `WireCodec.zigzagDecode32`).
fn zigzag_decode32(raw: u64) -> i32 {
    let v = raw as i32;
    ((v as u32 >> 1) as i32) ^ (-(v & 1))
}

/// video_streaming/video_playback_abr_request.proto - the SABR request body sent by UmpRequestHelper.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoPlaybackAbrRequest {
    pub client_abr_state: Option<ClientAbrState>,
    pub selected_format_ids: Vec<FormatId>,
    pub buffered_ranges: Vec<BufferedRange>,
    pub video_playback_ustreamer_config: Option<Vec<u8>>,
    pub lo: Option<Lo>,
    pub selected_audio_format_ids: Vec<FormatId>,
    pub selected_video_format_ids: Vec<FormatId>,
    pub streamer_context: Option<StreamerContext>,
    pub field21: Option<OQa>,
    pub field22: Option<i32>,
    pub field23: Option<i32>,
    pub field1000: Vec<Pqa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl VideoPlaybackAbrRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.client_abr_state {
            w.write_tag(1, 2);
            w.write_message(&x.encode());
        }
        for e in &self.selected_format_ids {
            w.write_tag(2, 2);
            w.write_message(&e.encode());
        }
        for e in &self.buffered_ranges {
            w.write_tag(3, 2);
            w.write_message(&e.encode());
        }
        if let Some(x) = &self.video_playback_ustreamer_config {
            w.write_tag(5, 2);
            w.write_bytes(x);
        }
        if let Some(x) = &self.lo {
            w.write_tag(6, 2);
            w.write_message(&x.encode());
        }
        for e in &self.selected_audio_format_ids {
            w.write_tag(16, 2);
            w.write_message(&e.encode());
        }
        for e in &self.selected_video_format_ids {
            w.write_tag(17, 2);
            w.write_message(&e.encode());
        }
        if let Some(x) = &self.streamer_context {
            w.write_tag(19, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field21 {
            w.write_tag(21, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.field22 {
            w.write_tag(22, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field23 {
            w.write_tag(23, 0);
            w.write_int32(x);
        }
        for e in &self.field1000 {
            w.write_tag(1000, 2);
            w.write_message(&e.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = VideoPlaybackAbrRequest::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.client_abr_state = Some(ClientAbrState::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.selected_format_ids
                            .push(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        out.buffered_ranges
                            .push(BufferedRange::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        out.video_playback_ustreamer_config = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        out.lo = Some(Lo::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                16 => {
                    if wt == 2 {
                        out.selected_audio_format_ids
                            .push(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                17 => {
                    if wt == 2 {
                        out.selected_video_format_ids
                            .push(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                19 => {
                    if wt == 2 {
                        out.streamer_context =
                            Some(StreamerContext::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                21 => {
                    if wt == 2 {
                        out.field21 = Some(OQa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                22 => {
                    if wt == 0 {
                        out.field22 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                23 => {
                    if wt == 0 {
                        out.field23 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                1000 => {
                    if wt == 2 {
                        out.field1000.push(Pqa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/client_abr_state.proto - largest request leaf (46 fields). Only SINT32 in the whole schema: last_manual_direction (tag 14). Nested enum EnabledTrackTypes lives in SabrEnums.kt.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientAbrState {
    pub time_since_last_manual_format_selection_ms: Option<i64>,
    pub last_manual_direction: Option<i32>,
    pub last_manual_selected_resolution: Option<i32>,
    pub detailed_network_type: Option<i32>,
    pub client_viewport_width: Option<i32>,
    pub client_viewport_height: Option<i32>,
    pub client_bitrate_cap_bytes_per_sec: Option<i64>,
    pub sticky_resolution: Option<i32>,
    pub client_viewport_is_flexible: Option<bool>,
    pub bandwidth_estimate: Option<i64>,
    pub min_audio_quality: Option<AudioQuality>,
    pub max_audio_quality: Option<AudioQuality>,
    pub video_quality_setting: Option<VideoQualitySetting>,
    pub audio_route: Option<PlaybackAudioRouteOutputType>,
    pub player_time_ms: Option<i64>,
    pub time_since_last_seek: Option<i64>,
    pub data_saver_mode: Option<bool>,
    pub network_metered_state: Option<NetworkMeteredState>,
    pub visibility: Option<i32>,
    pub playback_rate: Option<f32>,
    pub elapsed_wall_time_ms: Option<i64>,
    pub media_capabilities: Option<MediaCapabilities>,
    pub time_since_last_action_ms: Option<i64>,
    pub enabled_track_types_bitfield: Option<i32>,
    pub max_pacing_rate: Option<i32>,
    pub player_state: Option<i64>,
    pub drc_enabled: Option<bool>,
    pub field48: Option<i32>,
    pub field50: Option<i32>,
    pub field51: Option<i32>,
    pub sabr_report_request_cancellation_info: Option<i32>,
    pub disable_streaming_xhr: Option<bool>,
    pub field57: Option<i64>,
    pub prefer_vp9: Option<bool>,
    pub av1_quality_threshold: Option<i32>,
    pub field60: Option<i32>,
    pub is_prefetch: Option<bool>,
    pub sabr_support_quality_constraints: Option<bool>,
    pub sabr_license_constraint: Option<Vec<u8>>,
    pub allow_proxima_live_latency: Option<i32>,
    pub sabr_force_proxima: Option<i32>,
    pub field67: Option<i32>,
    pub sabr_force_max_network_interruption_duration_ms: Option<i64>,
    pub audio_track_id: Option<String>,
    pub enable_voice_boost: Option<bool>,
    pub playback_authorization: Option<PlaybackAuthorization>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl ClientAbrState {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.time_since_last_manual_format_selection_ms {
            w.write_tag(13, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.last_manual_direction {
            w.write_tag(14, 0);
            w.write_sint32(x);
        }
        if let Some(x) = self.last_manual_selected_resolution {
            w.write_tag(16, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.detailed_network_type {
            w.write_tag(17, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.client_viewport_width {
            w.write_tag(18, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.client_viewport_height {
            w.write_tag(19, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.client_bitrate_cap_bytes_per_sec {
            w.write_tag(20, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.sticky_resolution {
            w.write_tag(21, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.client_viewport_is_flexible {
            w.write_tag(22, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.bandwidth_estimate {
            w.write_tag(23, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.min_audio_quality {
            w.write_tag(24, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.max_audio_quality {
            w.write_tag(25, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.video_quality_setting {
            w.write_tag(26, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.audio_route {
            w.write_tag(27, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.player_time_ms {
            w.write_tag(28, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.time_since_last_seek {
            w.write_tag(29, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.data_saver_mode {
            w.write_tag(30, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.network_metered_state {
            w.write_tag(32, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.visibility {
            w.write_tag(34, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.playback_rate {
            w.write_tag(35, 5);
            w.write_float(x);
        }
        if let Some(x) = self.elapsed_wall_time_ms {
            w.write_tag(36, 0);
            w.write_int64(x);
        }
        if let Some(x) = &self.media_capabilities {
            w.write_tag(38, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.time_since_last_action_ms {
            w.write_tag(39, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.enabled_track_types_bitfield {
            w.write_tag(40, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_pacing_rate {
            w.write_tag(43, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.player_state {
            w.write_tag(44, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.drc_enabled {
            w.write_tag(46, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.field48 {
            w.write_tag(48, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field50 {
            w.write_tag(50, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field51 {
            w.write_tag(51, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.sabr_report_request_cancellation_info {
            w.write_tag(54, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.disable_streaming_xhr {
            w.write_tag(56, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.field57 {
            w.write_tag(57, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.prefer_vp9 {
            w.write_tag(58, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.av1_quality_threshold {
            w.write_tag(59, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field60 {
            w.write_tag(60, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.is_prefetch {
            w.write_tag(61, 0);
            w.write_bool(x);
        }
        if let Some(x) = self.sabr_support_quality_constraints {
            w.write_tag(62, 0);
            w.write_bool(x);
        }
        if let Some(x) = &self.sabr_license_constraint {
            w.write_tag(63, 2);
            w.write_bytes(x);
        }
        if let Some(x) = self.allow_proxima_live_latency {
            w.write_tag(64, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.sabr_force_proxima {
            w.write_tag(66, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field67 {
            w.write_tag(67, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.sabr_force_max_network_interruption_duration_ms {
            w.write_tag(68, 0);
            w.write_int64(x);
        }
        if let Some(x) = &self.audio_track_id {
            w.write_tag(69, 2);
            w.write_string(x);
        }
        if let Some(x) = self.enable_voice_boost {
            w.write_tag(76, 0);
            w.write_bool(x);
        }
        if let Some(x) = &self.playback_authorization {
            w.write_tag(79, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = ClientAbrState::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                13 => {
                    if wt == 0 {
                        out.time_since_last_manual_format_selection_ms =
                            Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                14 => {
                    if wt == 0 {
                        out.last_manual_direction = Some(zigzag_decode32(reader.read_varint()?));
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                16 => {
                    if wt == 0 {
                        out.last_manual_selected_resolution = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                17 => {
                    if wt == 0 {
                        out.detailed_network_type = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                18 => {
                    if wt == 0 {
                        out.client_viewport_width = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                19 => {
                    if wt == 0 {
                        out.client_viewport_height = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                20 => {
                    if wt == 0 {
                        out.client_bitrate_cap_bytes_per_sec = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                21 => {
                    if wt == 0 {
                        out.sticky_resolution = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                22 => {
                    if wt == 0 {
                        out.client_viewport_is_flexible = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                23 => {
                    if wt == 0 {
                        out.bandwidth_estimate = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                24 => {
                    if wt == 0 {
                        out.min_audio_quality =
                            AudioQuality::from_value(reader.read_varint()? as i32);
                        if out.min_audio_quality.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                25 => {
                    if wt == 0 {
                        out.max_audio_quality =
                            AudioQuality::from_value(reader.read_varint()? as i32);
                        if out.max_audio_quality.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                26 => {
                    if wt == 0 {
                        out.video_quality_setting =
                            VideoQualitySetting::from_value(reader.read_varint()? as i32);
                        if out.video_quality_setting.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                27 => {
                    if wt == 0 {
                        out.audio_route =
                            PlaybackAudioRouteOutputType::from_value(reader.read_varint()? as i32);
                        if out.audio_route.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                28 => {
                    if wt == 0 {
                        out.player_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                29 => {
                    if wt == 0 {
                        out.time_since_last_seek = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                30 => {
                    if wt == 0 {
                        out.data_saver_mode = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                32 => {
                    if wt == 0 {
                        out.network_metered_state =
                            NetworkMeteredState::from_value(reader.read_varint()? as i32);
                        if out.network_metered_state.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                34 => {
                    if wt == 0 {
                        out.visibility = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                35 => {
                    if wt == 5 {
                        out.playback_rate = Some(reader.read_float()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                36 => {
                    if wt == 0 {
                        out.elapsed_wall_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                38 => {
                    if wt == 2 {
                        out.media_capabilities =
                            Some(MediaCapabilities::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                39 => {
                    if wt == 0 {
                        out.time_since_last_action_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                40 => {
                    if wt == 0 {
                        out.enabled_track_types_bitfield = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                43 => {
                    if wt == 0 {
                        out.max_pacing_rate = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                44 => {
                    if wt == 0 {
                        out.player_state = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                46 => {
                    if wt == 0 {
                        out.drc_enabled = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                48 => {
                    if wt == 0 {
                        out.field48 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                50 => {
                    if wt == 0 {
                        out.field50 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                51 => {
                    if wt == 0 {
                        out.field51 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                54 => {
                    if wt == 0 {
                        out.sabr_report_request_cancellation_info =
                            Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                56 => {
                    if wt == 0 {
                        out.disable_streaming_xhr = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                57 => {
                    if wt == 0 {
                        out.field57 = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                58 => {
                    if wt == 0 {
                        out.prefer_vp9 = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                59 => {
                    if wt == 0 {
                        out.av1_quality_threshold = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                60 => {
                    if wt == 0 {
                        out.field60 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                61 => {
                    if wt == 0 {
                        out.is_prefetch = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                62 => {
                    if wt == 0 {
                        out.sabr_support_quality_constraints = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                63 => {
                    if wt == 2 {
                        out.sabr_license_constraint = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                64 => {
                    if wt == 0 {
                        out.allow_proxima_live_latency = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                66 => {
                    if wt == 0 {
                        out.sabr_force_proxima = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                67 => {
                    if wt == 0 {
                        out.field67 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                68 => {
                    if wt == 0 {
                        out.sabr_force_max_network_interruption_duration_ms =
                            Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                69 => {
                    if wt == 2 {
                        out.audio_track_id = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                76 => {
                    if wt == 0 {
                        out.enable_voice_boost = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                79 => {
                    if wt == 2 {
                        out.playback_authorization =
                            Some(PlaybackAuthorization::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/streamer_context.proto. unsent_sabr_contexts (tag 6) is a repeated INT32: the adapter encodes it unpacked (ProtoAdapter.INT32.asRepeated()); the decoder here accepts BOTH unpacked and packed forms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamerContext {
    pub client_info: Option<ClientInfo>,
    pub po_token: Option<Vec<u8>>,
    pub playback_cookie: Option<Vec<u8>>,
    pub gp: Option<Vec<u8>>,
    pub sabr_contexts: Vec<SabrContext>,
    pub unsent_sabr_contexts: Vec<i32>,
    pub field7: Option<String>,
    pub field8: Option<Gqa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl StreamerContext {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.client_info {
            w.write_tag(1, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.po_token {
            w.write_tag(2, 2);
            w.write_bytes(x);
        }
        if let Some(x) = &self.playback_cookie {
            w.write_tag(3, 2);
            w.write_bytes(x);
        }
        if let Some(x) = &self.gp {
            w.write_tag(4, 2);
            w.write_bytes(x);
        }
        for e in &self.sabr_contexts {
            w.write_tag(5, 2);
            w.write_message(&e.encode());
        }
        for e in &self.unsent_sabr_contexts {
            w.write_tag(6, 0);
            w.write_int32(*e);
        }
        if let Some(x) = &self.field7 {
            w.write_tag(7, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.field8 {
            w.write_tag(8, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = StreamerContext::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.client_info = Some(ClientInfo::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.po_token = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        out.playback_cookie = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        out.gp = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        out.sabr_contexts
                            .push(SabrContext::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => match wt {
                    0 => out.unsent_sabr_contexts.push(reader.read_varint()? as i32),
                    2 => {
                        let packed = reader.read_bytes()?;
                        let mut sub = WireReader::new(&packed);
                        while !sub.exhausted() {
                            out.unsent_sabr_contexts.push(sub.read_varint()? as i32);
                        }
                    }
                    _ => {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                },
                7 => {
                    if wt == 2 {
                        out.field7 = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                8 => {
                    if wt == 2 {
                        out.field8 = Some(Gqa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// StreamerContext.ClientInfo in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ClientInfo {
    pub device_make: Option<String>,
    pub device_model: Option<String>,
    pub client_name: Option<i32>,
    pub client_version: Option<String>,
    pub os_name: Option<String>,
    pub os_version: Option<String>,
    pub accept_language: Option<String>,
    pub accept_region: Option<String>,
    pub screen_width_points: Option<i32>,
    pub screen_height_points: Option<i32>,
    pub screen_width_inches: Option<f32>,
    pub screen_height_inches: Option<f32>,
    pub screen_pixel_density: Option<i32>,
    pub client_form_factor: Option<ClientFormFactor>,
    pub gmscore_version_code: Option<i32>,
    pub window_width_points: Option<i32>,
    pub window_height_points: Option<i32>,
    pub android_sdk_version: Option<i32>,
    pub screen_density_float: Option<f32>,
    pub utc_offset_minutes: Option<i64>,
    pub time_zone: Option<String>,
    pub chipset: Option<String>,
    pub gl_device_info: Option<GLDeviceInfo>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl ClientInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.device_make {
            w.write_tag(12, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.device_model {
            w.write_tag(13, 2);
            w.write_string(x);
        }
        if let Some(x) = self.client_name {
            w.write_tag(16, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.client_version {
            w.write_tag(17, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.os_name {
            w.write_tag(18, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.os_version {
            w.write_tag(19, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.accept_language {
            w.write_tag(21, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.accept_region {
            w.write_tag(22, 2);
            w.write_string(x);
        }
        if let Some(x) = self.screen_width_points {
            w.write_tag(37, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.screen_height_points {
            w.write_tag(38, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.screen_width_inches {
            w.write_tag(39, 5);
            w.write_float(x);
        }
        if let Some(x) = self.screen_height_inches {
            w.write_tag(40, 5);
            w.write_float(x);
        }
        if let Some(x) = self.screen_pixel_density {
            w.write_tag(41, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.client_form_factor {
            w.write_tag(46, 0);
            w.write_enum(x);
        }
        if let Some(x) = self.gmscore_version_code {
            w.write_tag(50, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.window_width_points {
            w.write_tag(55, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.window_height_points {
            w.write_tag(56, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.android_sdk_version {
            w.write_tag(64, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.screen_density_float {
            w.write_tag(65, 5);
            w.write_float(x);
        }
        if let Some(x) = self.utc_offset_minutes {
            w.write_tag(67, 0);
            w.write_int64(x);
        }
        if let Some(x) = &self.time_zone {
            w.write_tag(80, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.chipset {
            w.write_tag(92, 2);
            w.write_string(x);
        }
        if let Some(x) = &self.gl_device_info {
            w.write_tag(102, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = ClientInfo::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                12 => {
                    if wt == 2 {
                        out.device_make = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                13 => {
                    if wt == 2 {
                        out.device_model = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                16 => {
                    if wt == 0 {
                        out.client_name = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                17 => {
                    if wt == 2 {
                        out.client_version = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                18 => {
                    if wt == 2 {
                        out.os_name = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                19 => {
                    if wt == 2 {
                        out.os_version = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                21 => {
                    if wt == 2 {
                        out.accept_language = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                22 => {
                    if wt == 2 {
                        out.accept_region = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                37 => {
                    if wt == 0 {
                        out.screen_width_points = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                38 => {
                    if wt == 0 {
                        out.screen_height_points = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                39 => {
                    if wt == 5 {
                        out.screen_width_inches = Some(reader.read_float()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                40 => {
                    if wt == 5 {
                        out.screen_height_inches = Some(reader.read_float()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                41 => {
                    if wt == 0 {
                        out.screen_pixel_density = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                46 => {
                    if wt == 0 {
                        out.client_form_factor =
                            ClientFormFactor::from_value(reader.read_varint()? as i32);
                        if out.client_form_factor.is_none() {
                            unk.extend_from_slice(&bytes[start..reader.pos]);
                        }
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                50 => {
                    if wt == 0 {
                        out.gmscore_version_code = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                55 => {
                    if wt == 0 {
                        out.window_width_points = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                56 => {
                    if wt == 0 {
                        out.window_height_points = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                64 => {
                    if wt == 0 {
                        out.android_sdk_version = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                65 => {
                    if wt == 5 {
                        out.screen_density_float = Some(reader.read_float()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                67 => {
                    if wt == 0 {
                        out.utc_offset_minutes = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                80 => {
                    if wt == 2 {
                        out.time_zone = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                92 => {
                    if wt == 2 {
                        out.chipset = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                102 => {
                    if wt == 2 {
                        out.gl_device_info = Some(GLDeviceInfo::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// StreamerContext.GLDeviceInfo in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GLDeviceInfo {
    pub gl_renderer: Option<String>,
    pub gl_es_version_major: Option<i32>,
    pub gl_es_version_minor: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl GLDeviceInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.gl_renderer {
            w.write_tag(1, 2);
            w.write_string(x);
        }
        if let Some(x) = self.gl_es_version_major {
            w.write_tag(2, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.gl_es_version_minor {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = GLDeviceInfo::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.gl_renderer = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.gl_es_version_major = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.gl_es_version_minor = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// StreamerContext.SabrContext in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SabrContext {
    pub r#type: Option<i32>,
    pub value: Option<Vec<u8>>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SabrContext {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.r#type {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.value {
            w.write_tag(2, 2);
            w.write_bytes(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = SabrContext::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.r#type = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.value = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// StreamerContext.Gqa in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Gqa {
    pub field1: Option<Vec<u8>>,
    pub field2: Option<Hqa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Gqa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.field1 {
            w.write_tag(1, 2);
            w.write_bytes(x);
        }
        if let Some(x) = &self.field2 {
            w.write_tag(2, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Gqa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.field1 = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.field2 = Some(Hqa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// StreamerContext.Gqa.Hqa in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hqa {
    pub code: Option<i32>,
    pub message: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Hqa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.code {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.message {
            w.write_tag(2, 2);
            w.write_string(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Hqa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.code = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.message = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/buffered_range.proto. Tags 1-5 are REQUIRED in the original; PROTO_2 presence is still modelled with nullable fields here (a missing required field decodes as null rather than throwing, matching Square Wire's lenient decode).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BufferedRange {
    pub format_id: Option<FormatId>,
    pub start_time_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub start_segment_index: Option<i32>,
    pub end_segment_index: Option<i32>,
    pub time_range: Option<TimeRange>,
    pub field9: Option<Kob>,
    pub field11: Option<YPa>,
    pub field12: Option<YPa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl BufferedRange {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.format_id {
            w.write_tag(1, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.start_time_ms {
            w.write_tag(2, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.duration_ms {
            w.write_tag(3, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.start_segment_index {
            w.write_tag(4, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.end_segment_index {
            w.write_tag(5, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.time_range {
            w.write_tag(6, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field9 {
            w.write_tag(9, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field11 {
            w.write_tag(11, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field12 {
            w.write_tag(12, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = BufferedRange::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.format_id = Some(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.start_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.duration_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        out.start_segment_index = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        out.end_segment_index = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        out.time_range = Some(TimeRange::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                9 => {
                    if wt == 2 {
                        out.field9 = Some(Kob::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                11 => {
                    if wt == 2 {
                        out.field11 = Some(YPa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                12 => {
                    if wt == 2 {
                        out.field12 = Some(YPa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// Same shape as BufferedRange except tag 4 is a plain INT32 and tag 5 is sequence_number (video_streaming/video_playback_abr_request.proto).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Zpa {
    pub format_id: Option<FormatId>,
    pub start_time_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub field4: Option<i32>,
    pub sequence_number: Option<i32>,
    pub time_range: Option<TimeRange>,
    pub field9: Option<Kob>,
    pub field11: Option<YPa>,
    pub field12: Option<YPa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Zpa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.format_id {
            w.write_tag(1, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.start_time_ms {
            w.write_tag(2, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.duration_ms {
            w.write_tag(3, 0);
            w.write_int64(x);
        }
        if let Some(x) = self.field4 {
            w.write_tag(4, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.sequence_number {
            w.write_tag(5, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.time_range {
            w.write_tag(6, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field9 {
            w.write_tag(9, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field11 {
            w.write_tag(11, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = &self.field12 {
            w.write_tag(12, 2);
            w.write_message(&x.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Zpa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.format_id = Some(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.start_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.duration_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        out.field4 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        out.sequence_number = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        out.time_range = Some(TimeRange::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                9 => {
                    if wt == 2 {
                        out.field9 = Some(Kob::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                11 => {
                    if wt == 2 {
                        out.field11 = Some(YPa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                12 => {
                    if wt == 2 {
                        out.field12 = Some(YPa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/video_playback_abr_request.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pqa {
    pub format_ids: Vec<FormatId>,
    pub ud: Vec<Zpa>,
    pub clip_id: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Pqa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.format_ids {
            w.write_tag(1, 2);
            w.write_message(&e.encode());
        }
        for e in &self.ud {
            w.write_tag(2, 2);
            w.write_message(&e.encode());
        }
        if let Some(x) = &self.clip_id {
            w.write_tag(3, 2);
            w.write_string(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Pqa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.format_ids
                            .push(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.ud.push(Zpa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        out.clip_id = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/video_playback_abr_request.proto. Field names Lj/MZ are pre-obfuscated at source and carried as-is.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(non_snake_case)]
pub struct Lo {
    pub format_id: Option<FormatId>,
    pub Lj: Option<i32>,
    pub sequence_number: Option<i32>,
    pub field4: Option<Field4>,
    pub MZ: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Lo {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.format_id {
            w.write_tag(1, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.Lj {
            w.write_tag(2, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.sequence_number {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.field4 {
            w.write_tag(4, 2);
            w.write_message(&x.encode());
        }
        if let Some(x) = self.MZ {
            w.write_tag(5, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Lo::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.format_id = Some(FormatId::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.Lj = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.sequence_number = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        out.field4 = Some(Field4::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        out.MZ = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// Lo.Field4 in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field4 {
    pub field1: Option<i32>,
    pub field2: Option<i32>,
    pub field3: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Field4 {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.field1 {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field2 {
            w.write_tag(2, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field3 {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Field4::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.field1 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.field2 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.field3 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/video_playback_abr_request.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OQa {
    pub field1: Vec<String>,
    pub field2: Option<Vec<u8>>,
    pub field3: Option<String>,
    pub field4: Option<i32>,
    pub field5: Option<i32>,
    pub field6: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl OQa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.field1 {
            w.write_tag(1, 2);
            w.write_string(e);
        }
        if let Some(x) = &self.field2 {
            w.write_tag(2, 2);
            w.write_bytes(x);
        }
        if let Some(x) = &self.field3 {
            w.write_tag(3, 2);
            w.write_string(x);
        }
        if let Some(x) = self.field4 {
            w.write_tag(4, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field5 {
            w.write_tag(5, 0);
            w.write_int32(x);
        }
        if let Some(x) = &self.field6 {
            w.write_tag(6, 2);
            w.write_string(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = OQa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.field1.push(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.field2 = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        out.field3 = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        out.field4 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        out.field5 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        out.field6 = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/buffered_range.proto.
#[derive(Clone, Debug, Default, PartialEq)]
#[allow(non_snake_case)]
pub struct Kob {
    pub EW: Vec<Pa>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Kob {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.EW {
            w.write_tag(1, 2);
            w.write_message(&e.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Kob::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.EW.push(Pa::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// Kob.Pa in the original: 2 lmt UINT64.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Pa {
    pub video_id: Option<String>,
    pub lmt: Option<i64>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Pa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = &self.video_id {
            w.write_tag(1, 2);
            w.write_string(x);
        }
        if let Some(x) = self.lmt {
            w.write_tag(2, 0);
            w.write_uint64(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = Pa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.video_id = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.lmt = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/buffered_range.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct YPa {
    pub field1: Option<i32>,
    pub field2: Option<i32>,
    pub field3: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl YPa {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.field1 {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field2 {
            w.write_tag(2, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.field3 {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = YPa::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.field1 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.field2 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.field3 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// video_streaming/media_capabilities.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaCapabilities {
    pub video_format_capabilities: Vec<VideoFormatCapability>,
    pub audio_format_capabilities: Vec<AudioFormatCapability>,
    pub hdr_mode_bitmask: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl MediaCapabilities {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.video_format_capabilities {
            w.write_tag(1, 2);
            w.write_message(&e.encode());
        }
        for e in &self.audio_format_capabilities {
            w.write_tag(2, 2);
            w.write_message(&e.encode());
        }
        if let Some(x) = self.hdr_mode_bitmask {
            w.write_tag(5, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = MediaCapabilities::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        out.video_format_capabilities
                            .push(VideoFormatCapability::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        out.audio_format_capabilities
                            .push(AudioFormatCapability::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        out.hdr_mode_bitmask = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// MediaCapabilities.VideoFormatCapability in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VideoFormatCapability {
    pub video_codec: Option<i32>,
    pub max_height: Option<i32>,
    pub max_width: Option<i32>,
    pub max_framerate: Option<i32>,
    pub max_bitrate_bps: Option<i32>,
    pub is_10_bit_supported: Option<bool>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl VideoFormatCapability {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.video_codec {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_height {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_width {
            w.write_tag(4, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_framerate {
            w.write_tag(11, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_bitrate_bps {
            w.write_tag(12, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.is_10_bit_supported {
            w.write_tag(15, 0);
            w.write_bool(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = VideoFormatCapability::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.video_codec = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.max_height = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        out.max_width = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                11 => {
                    if wt == 0 {
                        out.max_framerate = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                12 => {
                    if wt == 0 {
                        out.max_bitrate_bps = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                15 => {
                    if wt == 0 {
                        out.is_10_bit_supported = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

/// MediaCapabilities.AudioFormatCapability in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AudioFormatCapability {
    pub audio_codec: Option<i32>,
    pub num_channels: Option<i32>,
    pub max_bitrate_bps: Option<i32>,
    pub spatial_capability_bitmask: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl AudioFormatCapability {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(x) = self.audio_codec {
            w.write_tag(1, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.num_channels {
            w.write_tag(2, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.max_bitrate_bps {
            w.write_tag(3, 0);
            w.write_int32(x);
        }
        if let Some(x) = self.spatial_capability_bitmask {
            w.write_tag(6, 0);
            w.write_int32(x);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut out = AudioFormatCapability::default();
        while !reader.exhausted() {
            let start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        out.audio_codec = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        out.num_channels = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        out.max_bitrate_bps = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        out.spatial_capability_bitmask = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        out.unknown_fields = unk;
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::super::messages_common::AuthorizedFormat;
    use super::*;

    /// Port of the Kotlin `check(fixture, expected, decode, encode)` helper:
    /// decode(fixture) == expected and encode(decoded) == fixture.
    fn check_fixture<T: PartialEq + std::fmt::Debug>(
        fixture: &[u8],
        expected: &T,
        decode: fn(&[u8]) -> WireResult<T>,
        encode: fn(&T) -> Vec<u8>,
    ) {
        let decoded = decode(fixture).unwrap();
        assert_eq!(expected, &decoded);
        assert_eq!(fixture, encode(&decoded).as_slice());
    }

    /// Port of the Kotlin `assertRoundTrip(message, encode, decode)` helper.
    fn assert_round_trip<T: PartialEq + std::fmt::Debug>(
        message: &T,
        encode: fn(&T) -> Vec<u8>,
        decode: fn(&[u8]) -> WireResult<T>,
    ) {
        let encoded = encode(message);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(message, &decoded);
        assert_eq!(encoded, encode(&decoded));
    }

    fn format_id(itag: i32) -> FormatId {
        FormatId {
            itag: Some(itag),
            ..Default::default()
        }
    }

    // ==================================================================
    // From SabrWireCodecTests
    // ==================================================================

    #[test]
    fn video_playback_abr_request_fixture() {
        // field 1 (client_abr_state, message): 0x0A, len 8:
        //   ClientAbrState{ field 21 (sticky_resolution): tag varint = 21<<3 = 168 -> 0xA8 0x01;
        //     720 = 80 + 5*128 -> 0xD0 0x05;
        //     field 28 (player_time_ms): tag = 28<<3 = 224 -> 0xE0 0x01;
        //     1500 = 92 + 11*128 -> 0xDC 0x0B }.
        // field 5 (video_playback_ustreamer_config, bytes): tag = 5<<3|2 = 0x2A, len 3, 01 02 03.
        // field 17 (selected_video_format_ids, message): tag varint = 17<<3|2 = 138 -> 0x8A 0x01,
        //   len 3, FormatId{itag=137} = 08 89 01.
        // (Fields are in ascending tag order: 1, 5, 17.)
        let fixture: &[u8] = &[
            0x0A, 0x08, 0xA8, 0x01, 0xD0, 0x05, 0xE0, 0x01, 0xDC, 0x0B, 0x2A, 0x03, 0x01, 0x02,
            0x03, 0x8A, 0x01, 0x03, 0x08, 0x89, 0x01,
        ];
        let expected = VideoPlaybackAbrRequest {
            client_abr_state: Some(ClientAbrState {
                sticky_resolution: Some(720),
                player_time_ms: Some(1500),
                ..Default::default()
            }),
            selected_video_format_ids: vec![format_id(137)],
            video_playback_ustreamer_config: Some(vec![0x01, 0x02, 0x03]),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            VideoPlaybackAbrRequest::decode,
            VideoPlaybackAbrRequest::encode,
        );
    }

    #[test]
    fn streamer_context_fixture() {
        // field 1 (client_info, message): 0x0A, len 9:
        //   ClientInfo{ field 16 (client_name): tag = 16<<3 = 128 -> 0x80 0x01, value 1;
        //     field 17 (client_version, string): tag = 17<<3|2 = 138 -> 0x8A 0x01, len 3, "2.0" }.
        // field 2 (po_token, bytes): 0x12, len 1, 0xAA.
        // field 5 (sabr_contexts, message): tag = 5<<3|2 = 0x2A, len 6:
        //   SabrContext{ field 1 (type): 0x08, 3; field 2 (value, bytes): 0x12, len 2, 01 02 }.
        // field 6 (unsent_sabr_contexts, repeated int32, UNPACKED): tag = 6<<3 = 0x30, 7; 0x30, 9.
        let fixture: &[u8] = &[
            0x0A, 0x09, 0x80, 0x01, 0x01, 0x8A, 0x01, 0x03, 0x32, 0x2E, 0x30, 0x12, 0x01, 0xAA,
            0x2A, 0x06, 0x08, 0x03, 0x12, 0x02, 0x01, 0x02, 0x30, 0x07, 0x30, 0x09,
        ];
        let expected = StreamerContext {
            client_info: Some(ClientInfo {
                client_name: Some(1),
                client_version: Some("2.0".to_string()),
                ..Default::default()
            }),
            po_token: Some(vec![0xAA]),
            sabr_contexts: vec![SabrContext {
                r#type: Some(3),
                value: Some(vec![0x01, 0x02]),
                ..Default::default()
            }],
            unsent_sabr_contexts: vec![7, 9],
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            StreamerContext::decode,
            StreamerContext::encode,
        );
    }

    #[test]
    fn streamer_context_packed_unsent_contexts_decode() {
        // Same field 6 but PACKED: tag = 6<<3|2 = 0x32, len 2, varints 7, 9.
        // The decoder accepts packed for repeated numeric fields even
        // though the encoder (like the original adapters) emits unpacked.
        let packed: &[u8] = &[0x32, 0x02, 0x07, 0x09];
        let decoded = StreamerContext::decode(packed).unwrap();
        assert_eq!(vec![7, 9], decoded.unsent_sabr_contexts);
        // Re-encode is the unpacked form.
        assert_eq!(vec![0x30, 0x07, 0x30, 0x09], decoded.encode());
    }

    #[test]
    fn client_abr_state_round_trip() {
        // Exercises the schema's only SINT32 (last_manual_direction: -3 -> zigzag 5),
        // a FLOAT (playback_rate), enums, bytes and a nested message.
        let state = ClientAbrState {
            time_since_last_manual_format_selection_ms: Some(123456),
            last_manual_direction: Some(-3),
            last_manual_selected_resolution: Some(1080),
            detailed_network_type: Some(4),
            client_viewport_width: Some(1920),
            client_viewport_height: Some(1080),
            client_bitrate_cap_bytes_per_sec: Some(8_000_000),
            sticky_resolution: Some(720),
            client_viewport_is_flexible: Some(false),
            bandwidth_estimate: Some(5_000_000),
            min_audio_quality: Some(AudioQuality::AudioQualityLow),
            max_audio_quality: Some(AudioQuality::AudioQualityHigh),
            video_quality_setting: Some(VideoQualitySetting::VideoQualitySettingHigherQuality),
            player_time_ms: Some(42_000),
            time_since_last_seek: Some(1000),
            data_saver_mode: Some(true),
            network_metered_state: Some(NetworkMeteredState::NetworkMeteredStateMetered),
            visibility: Some(1),
            playback_rate: Some(1.5),
            elapsed_wall_time_ms: Some(999),
            // Kotlin: EnabledTrackTypes.VIDEO_AND_AUDIO.value == 0.
            enabled_track_types_bitfield: Some(0),
            drc_enabled: Some(true),
            sabr_license_constraint: Some(vec![0x07, 0x07]),
            audio_track_id: Some("en.3".to_string()),
            playback_authorization: Some(PlaybackAuthorization {
                authorized_formats: vec![AuthorizedFormat {
                    track_type: Some(0),
                    is_hdr: Some(false),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_round_trip(&state, ClientAbrState::encode, ClientAbrState::decode);
        // Presence matters (PROTO_2): a set false / 0 must survive, an unset field must stay null.
        let decoded = ClientAbrState::decode(&state.encode()).unwrap();
        assert_eq!(Some(false), decoded.client_viewport_is_flexible);
        assert_eq!(None, decoded.prefer_vp9);
    }

    #[test]
    fn request_messages_round_trip() {
        assert_round_trip(
            &BufferedRange {
                format_id: Some(FormatId {
                    itag: Some(137),
                    last_modified: Some(5),
                    ..Default::default()
                }),
                start_time_ms: Some(0),
                duration_ms: Some(10000),
                start_segment_index: Some(0),
                end_segment_index: Some(3),
                time_range: Some(TimeRange {
                    start: Some(0),
                    duration: Some(10),
                    timescale: Some(1000),
                    ..Default::default()
                }),
                field9: Some(Kob {
                    EW: vec![Pa {
                        video_id: Some("v".to_string()),
                        lmt: Some(777),
                        ..Default::default()
                    }],
                    ..Default::default()
                }),
                field11: Some(YPa {
                    field1: Some(1),
                    field2: Some(2),
                    field3: Some(3),
                    ..Default::default()
                }),
                ..Default::default()
            },
            BufferedRange::encode,
            BufferedRange::decode,
        );
        assert_round_trip(
            &Zpa {
                format_id: Some(format_id(140)),
                start_time_ms: Some(5),
                duration_ms: Some(6),
                field4: Some(7),
                sequence_number: Some(8),
                field12: Some(YPa {
                    field1: Some(9),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Zpa::encode,
            Zpa::decode,
        );
        assert_round_trip(
            &Pqa {
                format_ids: vec![format_id(137), format_id(251)],
                ud: vec![Zpa {
                    format_id: Some(format_id(137)),
                    start_time_ms: Some(0),
                    duration_ms: Some(1),
                    field4: Some(0),
                    sequence_number: Some(0),
                    ..Default::default()
                }],
                clip_id: Some("clip1".to_string()),
                ..Default::default()
            },
            Pqa::encode,
            Pqa::decode,
        );
        assert_round_trip(
            &Lo {
                format_id: Some(format_id(137)),
                Lj: Some(11),
                sequence_number: Some(12),
                field4: Some(Field4 {
                    field1: Some(1),
                    field2: Some(2),
                    field3: Some(3),
                    ..Default::default()
                }),
                MZ: Some(13),
                ..Default::default()
            },
            Lo::encode,
            Lo::decode,
        );
        assert_round_trip(
            &OQa {
                field1: vec!["a".to_string(), "b".to_string()],
                field2: Some(vec![0x01]),
                field3: Some("c".to_string()),
                field4: Some(4),
                field5: Some(5),
                field6: Some("d".to_string()),
                ..Default::default()
            },
            OQa::encode,
            OQa::decode,
        );
        assert_round_trip(
            &MediaCapabilities {
                video_format_capabilities: vec![VideoFormatCapability {
                    video_codec: Some(1),
                    max_height: Some(1080),
                    max_width: Some(1920),
                    max_framerate: Some(60),
                    max_bitrate_bps: Some(12_000_000),
                    is_10_bit_supported: Some(true),
                    ..Default::default()
                }],
                audio_format_capabilities: vec![AudioFormatCapability {
                    audio_codec: Some(2),
                    num_channels: Some(2),
                    max_bitrate_bps: Some(256_000),
                    spatial_capability_bitmask: Some(3),
                    ..Default::default()
                }],
                hdr_mode_bitmask: Some(1),
                ..Default::default()
            },
            MediaCapabilities::encode,
            MediaCapabilities::decode,
        );
        assert_round_trip(
            &StreamerContext {
                client_info: Some(ClientInfo {
                    device_make: Some("Google".to_string()),
                    device_model: Some("Pixel".to_string()),
                    client_name: Some(1),
                    client_version: Some("2.0".to_string()),
                    os_name: Some("Android".to_string()),
                    os_version: Some("14".to_string()),
                    screen_width_inches: Some(2.5),
                    screen_density_float: Some(2.625),
                    utc_offset_minutes: Some(360),
                    client_form_factor: Some(ClientFormFactor::FormFactorVal1),
                    gl_device_info: Some(GLDeviceInfo {
                        gl_renderer: Some("Adreno".to_string()),
                        gl_es_version_major: Some(3),
                        gl_es_version_minor: Some(2),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                playback_cookie: Some(vec![0x01, 0x02]),
                gp: Some(vec![0x03]),
                sabr_contexts: vec![SabrContext {
                    r#type: Some(1),
                    value: Some(vec![0x09]),
                    ..Default::default()
                }],
                unsent_sabr_contexts: vec![1, 2],
                field7: Some("x".to_string()),
                field8: Some(Gqa {
                    field1: Some(vec![0x05]),
                    field2: Some(Hqa {
                        code: Some(200),
                        message: Some("ok".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                ..Default::default()
            },
            StreamerContext::encode,
            StreamerContext::decode,
        );
        assert_round_trip(
            &VideoPlaybackAbrRequest {
                client_abr_state: Some(ClientAbrState {
                    sticky_resolution: Some(360),
                    ..Default::default()
                }),
                selected_format_ids: vec![format_id(18)],
                buffered_ranges: vec![BufferedRange {
                    format_id: Some(format_id(18)),
                    start_time_ms: Some(0),
                    duration_ms: Some(5000),
                    start_segment_index: Some(0),
                    end_segment_index: Some(1),
                    ..Default::default()
                }],
                lo: Some(Lo {
                    format_id: Some(format_id(18)),
                    sequence_number: Some(1),
                    ..Default::default()
                }),
                selected_audio_format_ids: vec![format_id(251)],
                streamer_context: Some(StreamerContext {
                    client_info: Some(ClientInfo {
                        client_name: Some(1),
                        client_version: Some("2.0".to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                }),
                field21: Some(OQa {
                    field3: Some("q".to_string()),
                    ..Default::default()
                }),
                field22: Some(22),
                field23: Some(23),
                field1000: vec![Pqa {
                    clip_id: Some("c".to_string()),
                    ..Default::default()
                }],
                ..Default::default()
            },
            VideoPlaybackAbrRequest::encode,
            VideoPlaybackAbrRequest::decode,
        );
    }

    #[test]
    fn unknown_enum_value_is_preserved_in_abr_state() {
        // ClientAbrState.min_audio_quality (field 24, varint tag
        // 0xC0 0x01) with the unassigned value 99.
        let bytes: &[u8] = &[0xC0, 0x01, 0x63];
        let decoded = ClientAbrState::decode(bytes).unwrap();
        assert_eq!(None, decoded.min_audio_quality);
        assert_eq!(bytes, decoded.encode().as_slice());
        assert_eq!(decoded, ClientAbrState::decode(&decoded.encode()).unwrap());
    }

    // ==================================================================
    // From SabrWireInventoryFixtureTests
    // ==================================================================

    #[test]
    fn client_abr_state_fixture() {
        // Inventory (47 fields; this fixture exercises 24 of them, incl. the
        // schema's only SINT32 and one FLOAT). Tag/value derivations are in
        // the Kotlin test comments.
        let fixture: &[u8] = &[
            0x68, 0xC0, 0xC4, 0x07, 0x70, 0x05, 0x80, 0x01, 0xB8, 0x08, 0x88, 0x01, 0x04, 0x90,
            0x01, 0x80, 0x0F, 0x98, 0x01, 0xB8, 0x08, 0xA0, 0x01, 0x80, 0xA4, 0xE8, 0x03, 0xA8,
            0x01, 0xD0, 0x05, 0xB0, 0x01, 0x00, 0xB8, 0x01, 0xC0, 0x96, 0xB1, 0x02, 0xC0, 0x01,
            0x0A, 0xC8, 0x01, 0x1E, 0xD0, 0x01, 0x01, 0xD8, 0x01, 0x05, 0xE0, 0x01, 0x90, 0xC8,
            0x02, 0xF0, 0x01, 0x01, 0x80, 0x02, 0x02, 0x90, 0x02, 0x01, 0x9D, 0x02, 0x00, 0x00,
            0xC0, 0x3F, 0xC0, 0x02, 0x01, 0xF0, 0x02, 0x01, 0xFA, 0x03, 0x01, 0x07, 0xAA, 0x04,
            0x02, 0x65, 0x6E, 0xFA, 0x04, 0x06, 0x0A, 0x04, 0x08, 0x00, 0x10, 0x00,
        ];
        let expected = ClientAbrState {
            time_since_last_manual_format_selection_ms: Some(123456),
            last_manual_direction: Some(-3),
            last_manual_selected_resolution: Some(1080),
            detailed_network_type: Some(4),
            client_viewport_width: Some(1920),
            client_viewport_height: Some(1080),
            client_bitrate_cap_bytes_per_sec: Some(8_000_000),
            sticky_resolution: Some(720),
            client_viewport_is_flexible: Some(false),
            bandwidth_estimate: Some(5_000_000),
            min_audio_quality: Some(AudioQuality::AudioQualityLow),
            max_audio_quality: Some(AudioQuality::AudioQualityHigh),
            video_quality_setting: Some(VideoQualitySetting::VideoQualitySettingHigherQuality),
            audio_route: Some(
                PlaybackAudioRouteOutputType::PlaybackAudioRouteOutputTypeBuiltInSpeaker,
            ),
            player_time_ms: Some(42_000),
            data_saver_mode: Some(true),
            network_metered_state: Some(NetworkMeteredState::NetworkMeteredStateMetered),
            visibility: Some(1),
            playback_rate: Some(1.5),
            enabled_track_types_bitfield: Some(1),
            drc_enabled: Some(true),
            sabr_license_constraint: Some(vec![0x07]),
            audio_track_id: Some("en".to_string()),
            playback_authorization: Some(PlaybackAuthorization {
                authorized_formats: vec![AuthorizedFormat {
                    track_type: Some(0),
                    is_hdr: Some(false),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            ClientAbrState::decode,
            ClientAbrState::encode,
        );
    }

    #[test]
    fn client_info_fixture() {
        // Inventory (StreamerContext.ClientInfo): 12 device_make, 13 device_model (STRING);
        // 16 client_name INT32; 17 client_version, 18 os_name, 19 os_version,
        // 21 accept_language, 22 accept_region (STRING); 37 screen_width_points,
        // 38 screen_height_points (INT32); 39 screen_width_inches, 40 screen_height_inches
        // (FLOAT, wire type 5); 41 screen_pixel_density INT32; 46 client_form_factor enum;
        // 50 gmscore_version_code; 55 window_width_points; 56 window_height_points;
        // 64 android_sdk_version; 65 screen_density_float FLOAT; 67 utc_offset_minutes INT64;
        // 80 time_zone, 92 chipset (STRING); 102 gl_device_info message.
        let fixture: &[u8] = &[
            0x62, 0x06, 0x47, 0x6F, 0x6F, 0x67, 0x6C, 0x65, 0x6A, 0x05, 0x50, 0x69, 0x78, 0x65,
            0x6C, 0x80, 0x01, 0x01, 0x8A, 0x01, 0x03, 0x32, 0x2E, 0x30, 0x92, 0x01, 0x07, 0x41,
            0x6E, 0x64, 0x72, 0x6F, 0x69, 0x64, 0x9A, 0x01, 0x02, 0x31, 0x34, 0xAA, 0x01, 0x02,
            0x65, 0x6E, 0xB2, 0x01, 0x02, 0x55, 0x53, 0xA8, 0x02, 0xB8, 0x08, 0xB0, 0x02, 0xE0,
            0x12, 0xBD, 0x02, 0x00, 0x00, 0x20, 0x40, 0xC5, 0x02, 0x00, 0x00, 0xB0, 0x40, 0xC8,
            0x02, 0xA4, 0x03, 0xF0, 0x02, 0x01, 0x90, 0x03, 0x18, 0xB8, 0x03, 0xB8, 0x08, 0xC0,
            0x03, 0xE0, 0x12, 0x80, 0x04, 0x22, 0x8D, 0x04, 0x00, 0x00, 0x28, 0x40, 0x98, 0x04,
            0xE8, 0x02, 0x82, 0x05, 0x03, 0x55, 0x54, 0x43, 0xE2, 0x05, 0x01, 0x78, 0xB2, 0x06,
            0x0C, 0x0A, 0x06, 0x41, 0x64, 0x72, 0x65, 0x6E, 0x6F, 0x10, 0x03, 0x18, 0x02,
        ];
        let expected = ClientInfo {
            device_make: Some("Google".to_string()),
            device_model: Some("Pixel".to_string()),
            client_name: Some(1),
            client_version: Some("2.0".to_string()),
            os_name: Some("Android".to_string()),
            os_version: Some("14".to_string()),
            accept_language: Some("en".to_string()),
            accept_region: Some("US".to_string()),
            screen_width_points: Some(1080),
            screen_height_points: Some(2400),
            screen_width_inches: Some(2.5),
            screen_height_inches: Some(5.5),
            screen_pixel_density: Some(420),
            client_form_factor: Some(ClientFormFactor::FormFactorVal1),
            gmscore_version_code: Some(24),
            window_width_points: Some(1080),
            window_height_points: Some(2400),
            android_sdk_version: Some(34),
            screen_density_float: Some(2.625),
            utc_offset_minutes: Some(360),
            time_zone: Some("UTC".to_string()),
            chipset: Some("x".to_string()),
            gl_device_info: Some(GLDeviceInfo {
                gl_renderer: Some("Adreno".to_string()),
                gl_es_version_major: Some(3),
                gl_es_version_minor: Some(2),
                ..Default::default()
            }),
            ..Default::default()
        };
        check_fixture(fixture, &expected, ClientInfo::decode, ClientInfo::encode);
    }

    #[test]
    fn gl_device_info_fixture() {
        // Inventory (StreamerContext.GLDeviceInfo): 1 gl_renderer STRING, 2/3 version INT32.
        let fixture: &[u8] = &[
            0x0A, 0x06, 0x41, 0x64, 0x72, 0x65, 0x6E, 0x6F, 0x10, 0x03, 0x18, 0x02,
        ];
        let expected = GLDeviceInfo {
            gl_renderer: Some("Adreno".to_string()),
            gl_es_version_major: Some(3),
            gl_es_version_minor: Some(2),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            GLDeviceInfo::decode,
            GLDeviceInfo::encode,
        );
    }

    #[test]
    fn sabr_context_nested_fixture() {
        // Inventory (StreamerContext.SabrContext): 1 type INT32, 2 value BYTES.
        let fixture: &[u8] = &[0x08, 0x03, 0x12, 0x02, 0x01, 0x02];
        let expected = SabrContext {
            r#type: Some(3),
            value: Some(vec![0x01, 0x02]),
            ..Default::default()
        };
        check_fixture(fixture, &expected, SabrContext::decode, SabrContext::encode);
    }

    #[test]
    fn gqa_fixture() {
        // Inventory (StreamerContext.Gqa): 1 field1 BYTES, 2 field2 Hqa message.
        // f2 len 7: Hqa{200 -> 08 C8 01; "ok" -> 12 02 6F 6B}.
        let fixture: &[u8] = &[
            0x0A, 0x01, 0x05, 0x12, 0x07, 0x08, 0xC8, 0x01, 0x12, 0x02, 0x6F, 0x6B,
        ];
        let expected = Gqa {
            field1: Some(vec![0x05]),
            field2: Some(Hqa {
                code: Some(200),
                message: Some("ok".to_string()),
                ..Default::default()
            }),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Gqa::decode, Gqa::encode);
    }

    #[test]
    fn hqa_fixture() {
        // Inventory (StreamerContext.Gqa.Hqa): 1 code INT32 (200 -> C8 01), 2 message STRING.
        let fixture: &[u8] = &[0x08, 0xC8, 0x01, 0x12, 0x02, 0x6F, 0x6B];
        let expected = Hqa {
            code: Some(200),
            message: Some("ok".to_string()),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Hqa::decode, Hqa::encode);
    }

    #[test]
    fn buffered_range_fixture() {
        // Inventory: 1 format_id FormatId req; 2 start_time_ms, 3 duration_ms (INT64 req);
        // 4 start_segment_index, 5 end_segment_index (INT32 req); 6 time_range TimeRange;
        // 9 field9 Kob; 11 field11 YPa; 12 field12 YPa.
        let fixture: &[u8] = &[
            0x0A, 0x05, 0x08, 0x89, 0x01, 0x10, 0x05, 0x10, 0x00, 0x18, 0x90, 0x4E, 0x20, 0x00,
            0x28, 0x03, 0x32, 0x07, 0x08, 0x00, 0x10, 0x0A, 0x18, 0xE8, 0x07, 0x4A, 0x08, 0x0A,
            0x06, 0x0A, 0x01, 0x76, 0x10, 0x89, 0x06, 0x5A, 0x06, 0x08, 0x01, 0x10, 0x02, 0x18,
            0x03, 0x62, 0x02, 0x08, 0x09,
        ];
        let expected = BufferedRange {
            format_id: Some(FormatId {
                itag: Some(137),
                last_modified: Some(5),
                ..Default::default()
            }),
            start_time_ms: Some(0),
            duration_ms: Some(10000),
            start_segment_index: Some(0),
            end_segment_index: Some(3),
            time_range: Some(TimeRange {
                start: Some(0),
                duration: Some(10),
                timescale: Some(1000),
                ..Default::default()
            }),
            field9: Some(Kob {
                EW: vec![Pa {
                    video_id: Some("v".to_string()),
                    lmt: Some(777),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            field11: Some(YPa {
                field1: Some(1),
                field2: Some(2),
                field3: Some(3),
                ..Default::default()
            }),
            field12: Some(YPa {
                field1: Some(9),
                ..Default::default()
            }),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            BufferedRange::decode,
            BufferedRange::encode,
        );
    }

    #[test]
    fn zpa_fixture() {
        // Inventory: like BufferedRange but 4 field4 INT32 req, 5 sequence_number INT32 req.
        // FormatId{140} = 08 8C 01 (140 = 12 + 1*128). f12 tag 0x62 len 2: YPa{9}.
        let fixture: &[u8] = &[
            0x0A, 0x03, 0x08, 0x8C, 0x01, 0x10, 0x05, 0x18, 0x06, 0x20, 0x07, 0x28, 0x08, 0x62,
            0x02, 0x08, 0x09,
        ];
        let expected = Zpa {
            format_id: Some(format_id(140)),
            start_time_ms: Some(5),
            duration_ms: Some(6),
            field4: Some(7),
            sequence_number: Some(8),
            field12: Some(YPa {
                field1: Some(9),
                ..Default::default()
            }),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Zpa::decode, Zpa::encode);
    }

    #[test]
    fn pqa_fixture() {
        // Inventory: 1 format_ids List<FormatId>; 2 ud List<Zpa>; 3 clip_id STRING.
        // FormatId{251} = 08 FB 01 (251 = 123 + 1*128).
        // Zpa entry len 13: 0A 03 (FormatId{137}) 10 00 18 01 20 00 28 00.
        let fixture: &[u8] = &[
            0x0A, 0x03, 0x08, 0x89, 0x01, 0x0A, 0x03, 0x08, 0xFB, 0x01, 0x12, 0x0D, 0x0A, 0x03,
            0x08, 0x89, 0x01, 0x10, 0x00, 0x18, 0x01, 0x20, 0x00, 0x28, 0x00, 0x1A, 0x02, 0x63,
            0x31,
        ];
        let expected = Pqa {
            format_ids: vec![format_id(137), format_id(251)],
            ud: vec![Zpa {
                format_id: Some(format_id(137)),
                start_time_ms: Some(0),
                duration_ms: Some(1),
                field4: Some(0),
                sequence_number: Some(0),
                ..Default::default()
            }],
            clip_id: Some("c1".to_string()),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Pqa::decode, Pqa::encode);
    }

    #[test]
    fn lo_fixture() {
        // Inventory: 1 format_id; 2 Lj INT32; 3 sequence_number INT32; 4 field4 Lo.Field4; 5 MZ INT32.
        // f4 tag 0x22 len 6: Field4{1,2,3} = 08 01 10 02 18 03.
        let fixture: &[u8] = &[
            0x0A, 0x03, 0x08, 0x89, 0x01, 0x10, 0x0B, 0x18, 0x0C, 0x22, 0x06, 0x08, 0x01, 0x10,
            0x02, 0x18, 0x03, 0x28, 0x0D,
        ];
        let expected = Lo {
            format_id: Some(format_id(137)),
            Lj: Some(11),
            sequence_number: Some(12),
            field4: Some(Field4 {
                field1: Some(1),
                field2: Some(2),
                field3: Some(3),
                ..Default::default()
            }),
            MZ: Some(13),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Lo::decode, Lo::encode);
    }

    #[test]
    fn lo_field4_fixture() {
        // Inventory (Lo.Field4): 1/2/3 field1/field2/field3 INT32.
        let fixture: &[u8] = &[0x08, 0x01, 0x10, 0x02, 0x18, 0x03];
        let expected = Field4 {
            field1: Some(1),
            field2: Some(2),
            field3: Some(3),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Field4::decode, Field4::encode);
    }

    #[test]
    fn oqa_fixture() {
        // Inventory: 1 field1 List<String> repeated; 2 field2 BYTES; 3 field3 STRING;
        // 4 field4, 5 field5 INT32; 6 field6 STRING (tag = 6<<3|2 = 0x32).
        let fixture: &[u8] = &[
            0x0A, 0x01, 0x61, 0x0A, 0x01, 0x62, 0x12, 0x01, 0x01, 0x1A, 0x01, 0x63, 0x20, 0x04,
            0x28, 0x05, 0x32, 0x01, 0x64,
        ];
        let expected = OQa {
            field1: vec!["a".to_string(), "b".to_string()],
            field2: Some(vec![0x01]),
            field3: Some("c".to_string()),
            field4: Some(4),
            field5: Some(5),
            field6: Some("d".to_string()),
            ..Default::default()
        };
        check_fixture(fixture, &expected, OQa::decode, OQa::encode);
    }

    #[test]
    fn kob_fixture() {
        // Inventory: 1 EW List<Kob.Pa> repeated. Pa: 1 video_id STRING, 2 lmt UINT64.
        // Pa{"v",777} len 6 = 0A 01 76 10 89 06; Pa{"w",888} len 6 = 0A 01 77 10 F8 06
        // (888 = 120 + 6*128 -> F8 06).
        let fixture: &[u8] = &[
            0x0A, 0x06, 0x0A, 0x01, 0x76, 0x10, 0x89, 0x06, 0x0A, 0x06, 0x0A, 0x01, 0x77, 0x10,
            0xF8, 0x06,
        ];
        let expected = Kob {
            EW: vec![
                Pa {
                    video_id: Some("v".to_string()),
                    lmt: Some(777),
                    ..Default::default()
                },
                Pa {
                    video_id: Some("w".to_string()),
                    lmt: Some(888),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        check_fixture(fixture, &expected, Kob::decode, Kob::encode);
    }

    #[test]
    fn kob_pa_fixture() {
        // Inventory (Kob.Pa): 1 video_id STRING, 2 lmt UINT64 (777 -> 89 06).
        let fixture: &[u8] = &[0x0A, 0x01, 0x76, 0x10, 0x89, 0x06];
        let expected = Pa {
            video_id: Some("v".to_string()),
            lmt: Some(777),
            ..Default::default()
        };
        check_fixture(fixture, &expected, Pa::decode, Pa::encode);
    }

    #[test]
    fn ypa_fixture() {
        // Inventory: 1/2/3 field1/field2/field3 INT32.
        let fixture: &[u8] = &[0x08, 0x01, 0x10, 0x02, 0x18, 0x03];
        let expected = YPa {
            field1: Some(1),
            field2: Some(2),
            field3: Some(3),
            ..Default::default()
        };
        check_fixture(fixture, &expected, YPa::decode, YPa::encode);
    }

    #[test]
    fn video_format_capability_fixture() {
        // Inventory: 1 video_codec, 3 max_height, 4 max_width, 11 max_framerate,
        // 12 max_bitrate_bps (INT32), 15 is_10_bit_supported BOOL.
        let fixture: &[u8] = &[
            0x08, 0x01, 0x18, 0xB8, 0x08, 0x20, 0x80, 0x0F, 0x58, 0x3C, 0x60, 0x80, 0xB6, 0xDC,
            0x05, 0x78, 0x01,
        ];
        let expected = VideoFormatCapability {
            video_codec: Some(1),
            max_height: Some(1080),
            max_width: Some(1920),
            max_framerate: Some(60),
            max_bitrate_bps: Some(12_000_000),
            is_10_bit_supported: Some(true),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            VideoFormatCapability::decode,
            VideoFormatCapability::encode,
        );
    }

    #[test]
    fn audio_format_capability_fixture() {
        // Inventory: 1 audio_codec, 2 num_channels, 3 max_bitrate_bps, 6 spatial_capability_bitmask.
        // 256000 = 0 + 80*128 + 15*16384 -> 80 D0 0F. f6 tag = 6<<3 = 0x30.
        let fixture: &[u8] = &[0x08, 0x02, 0x10, 0x02, 0x18, 0x80, 0xD0, 0x0F, 0x30, 0x03];
        let expected = AudioFormatCapability {
            audio_codec: Some(2),
            num_channels: Some(2),
            max_bitrate_bps: Some(256_000),
            spatial_capability_bitmask: Some(3),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            AudioFormatCapability::decode,
            AudioFormatCapability::encode,
        );
    }

    #[test]
    fn media_capabilities_fixture() {
        // Inventory: 1 video_format_capabilities, 2 audio_format_capabilities (repeated
        // messages), 5 hdr_mode_bitmask INT32 (tag 0x28). Inner bytes as in the two
        // standalone capability fixtures above (lens 17 and 10).
        let fixture: &[u8] = &[
            0x0A, 0x11, 0x08, 0x01, 0x18, 0xB8, 0x08, 0x20, 0x80, 0x0F, 0x58, 0x3C, 0x60, 0x80,
            0xB6, 0xDC, 0x05, 0x78, 0x01, 0x12, 0x0A, 0x08, 0x02, 0x10, 0x02, 0x18, 0x80, 0xD0,
            0x0F, 0x30, 0x03, 0x28, 0x01,
        ];
        let expected = MediaCapabilities {
            video_format_capabilities: vec![VideoFormatCapability {
                video_codec: Some(1),
                max_height: Some(1080),
                max_width: Some(1920),
                max_framerate: Some(60),
                max_bitrate_bps: Some(12_000_000),
                is_10_bit_supported: Some(true),
                ..Default::default()
            }],
            audio_format_capabilities: vec![AudioFormatCapability {
                audio_codec: Some(2),
                num_channels: Some(2),
                max_bitrate_bps: Some(256_000),
                spatial_capability_bitmask: Some(3),
                ..Default::default()
            }],
            hdr_mode_bitmask: Some(1),
            ..Default::default()
        };
        check_fixture(
            fixture,
            &expected,
            MediaCapabilities::decode,
            MediaCapabilities::encode,
        );
    }
}
