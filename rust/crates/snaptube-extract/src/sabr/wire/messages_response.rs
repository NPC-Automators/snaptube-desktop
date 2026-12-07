//! SABR response-side wire messages (port of `SabrMessagesResponse.kt`,
//! Wave K4a hand-written Square Wire codecs for the SABR proto schema,
//! EXTRACTOR-RE.md s5.1). Rules that apply to every message in this module:
//!
//!  - PROTO_2 semantics: every singular field is nullable (`Option`) so
//!    presence is preserved; encode omits `None` fields. Repeated fields
//!    default to an empty list.
//!  - Unknown fields are preserved verbatim in `unknown_fields` (raw tag +
//!    value bytes) and appended on encode, mirroring Square Wire, so a
//!    decode -> encode round trip is byte-exact for data this codec does
//!    not model.
//!  - Unknown ENUM values decode to `None` but are PRESERVED via
//!    `unknown_fields` (K7-A2) (documented divergence; see the enums module).
//!  - Repeated numeric fields are encoded unpacked (the decompiled
//!    adapters use ProtoAdapter.asRepeated() everywhere - no packed
//!    adapter exists in the proto set) and decoded from BOTH unpacked and
//!    packed forms.
//!  - Fields are encoded in ascending tag order, as the Square Wire
//!    adapters do.
//!  - `PartialEq` compares `Vec<u8>` fields (and `unknown_fields`) by
//!    content, replacing the Kotlin equals/hashCode overrides.

use super::codec::{WireReader, WireResult, WireWriter};
use super::enums::{
    MediaHeaderCompression, SabrContextUpdateScope, SabrContextUpdateWritePolicy, SabrEnum,
};
use super::messages_common::{FormatId, Range, TimeRange};

/// video_streaming/media_header.proto. header_id is UINT32; lmt and start_data_range are UINT64; the rest of the numeric fields are signed. Nested enum Compression lives in the enums module as MediaHeaderCompression.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaHeader {
    pub header_id: Option<i32>,
    pub video_id: Option<String>,
    pub itag: Option<i32>,
    pub lmt: Option<i64>,
    pub xtags: Option<String>,
    pub start_data_range: Option<i64>,
    pub compression: Option<MediaHeaderCompression>,
    pub is_init_seg: Option<bool>,
    pub sequence_number: Option<i64>,
    pub field10: Option<i64>,
    pub start_ms: Option<i32>,
    pub duration_ms: Option<i32>,
    pub format_id: Option<FormatId>,
    pub content_length: Option<i64>,
    pub time_range: Option<TimeRange>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl MediaHeader {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.header_id {
            w.write_tag(1, 0);
            w.write_uint32(v);
        }
        if let Some(v) = &self.video_id {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        if let Some(v) = self.itag {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.lmt {
            w.write_tag(4, 0);
            w.write_uint64(v);
        }
        if let Some(v) = &self.xtags {
            w.write_tag(5, 2);
            w.write_string(v);
        }
        if let Some(v) = self.start_data_range {
            w.write_tag(6, 0);
            w.write_uint64(v);
        }
        if let Some(v) = self.compression {
            w.write_tag(7, 0);
            w.write_enum(v);
        }
        if let Some(v) = self.is_init_seg {
            w.write_tag(8, 0);
            w.write_bool(v);
        }
        if let Some(v) = self.sequence_number {
            w.write_tag(9, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.field10 {
            w.write_tag(10, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.start_ms {
            w.write_tag(11, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.duration_ms {
            w.write_tag(12, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.format_id {
            w.write_tag(13, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = self.content_length {
            w.write_tag(14, 0);
            w.write_int64(v);
        }
        if let Some(v) = &self.time_range {
            w.write_tag(15, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_header_id: Option<i32> = None;
        let mut f_video_id: Option<String> = None;
        let mut f_itag: Option<i32> = None;
        let mut f_lmt: Option<i64> = None;
        let mut f_xtags: Option<String> = None;
        let mut f_start_data_range: Option<i64> = None;
        let mut f_compression: Option<MediaHeaderCompression> = None;
        let mut f_is_init_seg: Option<bool> = None;
        let mut f_sequence_number: Option<i64> = None;
        let mut f_field10: Option<i64> = None;
        let mut f_start_ms: Option<i32> = None;
        let mut f_duration_ms: Option<i32> = None;
        let mut f_format_id: Option<FormatId> = None;
        let mut f_content_length: Option<i64> = None;
        let mut f_time_range: Option<TimeRange> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_header_id = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_video_id = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        f_itag = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        f_lmt = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        f_xtags = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        f_start_data_range = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 0 {
                        let v = r.read_varint()? as i32;
                        match MediaHeaderCompression::from_value(v) {
                            Some(e) => f_compression = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                8 => {
                    if wt == 0 {
                        f_is_init_seg = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                9 => {
                    if wt == 0 {
                        f_sequence_number = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                10 => {
                    if wt == 0 {
                        f_field10 = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                11 => {
                    if wt == 0 {
                        f_start_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                12 => {
                    if wt == 0 {
                        f_duration_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                13 => {
                    if wt == 2 {
                        f_format_id = Some(FormatId::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                14 => {
                    if wt == 0 {
                        f_content_length = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                15 => {
                    if wt == 2 {
                        f_time_range = Some(TimeRange::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            header_id: f_header_id,
            video_id: f_video_id,
            itag: f_itag,
            lmt: f_lmt,
            xtags: f_xtags,
            start_data_range: f_start_data_range,
            compression: f_compression,
            is_init_seg: f_is_init_seg,
            sequence_number: f_sequence_number,
            field10: f_field10,
            start_ms: f_start_ms,
            duration_ms: f_duration_ms,
            format_id: f_format_id,
            content_length: f_content_length,
            time_range: f_time_range,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/format_initialization_metadata.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormatInitializationMetadata {
    pub video_id: Option<String>,
    pub format_id: Option<FormatId>,
    pub end_time_ms: Option<i32>,
    pub field4: Option<i32>,
    pub mime_type: Option<String>,
    pub init_range: Option<Range>,
    pub index_range: Option<Range>,
    pub field8: Option<i32>,
    pub duration_ms: Option<i32>,
    pub field10: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl FormatInitializationMetadata {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.video_id {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.format_id {
            w.write_tag(2, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = self.end_time_ms {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.field4 {
            w.write_tag(4, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.mime_type {
            w.write_tag(5, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.init_range {
            w.write_tag(6, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.index_range {
            w.write_tag(7, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = self.field8 {
            w.write_tag(8, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.duration_ms {
            w.write_tag(9, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.field10 {
            w.write_tag(10, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_video_id: Option<String> = None;
        let mut f_format_id: Option<FormatId> = None;
        let mut f_end_time_ms: Option<i32> = None;
        let mut f_field4: Option<i32> = None;
        let mut f_mime_type: Option<String> = None;
        let mut f_init_range: Option<Range> = None;
        let mut f_index_range: Option<Range> = None;
        let mut f_field8: Option<i32> = None;
        let mut f_duration_ms: Option<i32> = None;
        let mut f_field10: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_video_id = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_format_id = Some(FormatId::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        f_end_time_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        f_field4 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        f_mime_type = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        f_init_range = Some(Range::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 2 {
                        f_index_range = Some(Range::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                8 => {
                    if wt == 0 {
                        f_field8 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                9 => {
                    if wt == 0 {
                        f_duration_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                10 => {
                    if wt == 0 {
                        f_field10 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            video_id: f_video_id,
            format_id: f_format_id,
            end_time_ms: f_end_time_ms,
            field4: f_field4,
            mime_type: f_mime_type,
            init_range: f_init_range,
            index_range: f_index_range,
            field8: f_field8,
            duration_ms: f_duration_ms,
            field10: f_field10,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/next_request_policy.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NextRequestPolicy {
    pub target_audio_readahead_ms: Option<i32>,
    pub target_video_readahead_ms: Option<i32>,
    pub backoff_time_ms: Option<i32>,
    pub playback_cookie: Option<PlaybackCookie>,
    pub video_id: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl NextRequestPolicy {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.target_audio_readahead_ms {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.target_video_readahead_ms {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.backoff_time_ms {
            w.write_tag(4, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.playback_cookie {
            w.write_tag(7, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.video_id {
            w.write_tag(8, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_target_audio_readahead_ms: Option<i32> = None;
        let mut f_target_video_readahead_ms: Option<i32> = None;
        let mut f_backoff_time_ms: Option<i32> = None;
        let mut f_playback_cookie: Option<PlaybackCookie> = None;
        let mut f_video_id: Option<String> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_target_audio_readahead_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_target_video_readahead_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        f_backoff_time_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 2 {
                        f_playback_cookie = Some(PlaybackCookie::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                8 => {
                    if wt == 2 {
                        f_video_id = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            target_audio_readahead_ms: f_target_audio_readahead_ms,
            target_video_readahead_ms: f_target_video_readahead_ms,
            backoff_time_ms: f_backoff_time_ms,
            playback_cookie: f_playback_cookie,
            video_id: f_video_id,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/playback_cookie.proto. Re-serialised into the next request as StreamerContext.playback_cookie bytes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackCookie {
    pub field1: Option<i32>,
    pub field2: Option<i32>,
    pub video_fmt: Option<FormatId>,
    pub audio_fmt: Option<FormatId>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl PlaybackCookie {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.field1 {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.field2 {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.video_fmt {
            w.write_tag(7, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.audio_fmt {
            w.write_tag(8, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_field1: Option<i32> = None;
        let mut f_field2: Option<i32> = None;
        let mut f_video_fmt: Option<FormatId> = None;
        let mut f_audio_fmt: Option<FormatId> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_field1 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_field2 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 2 {
                        f_video_fmt = Some(FormatId::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                8 => {
                    if wt == 2 {
                        f_audio_fmt = Some(FormatId::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            field1: f_field1,
            field2: f_field2,
            video_fmt: f_video_fmt,
            audio_fmt: f_audio_fmt,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/sabr_redirect.proto - url is the only field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SabrRedirect {
    pub url: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SabrRedirect {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.url {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_url: Option<String> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_url = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            url: f_url,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/sabr_error.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SabrError {
    pub r#type: Option<String>,
    pub code: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SabrError {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.r#type {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = self.code {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_type: Option<String> = None;
        let mut f_code: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_type = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_code = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            r#type: f_type,
            code: f_code,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/reload_player_response.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReloadPlaybackParams {
    pub token: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl ReloadPlaybackParams {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.token {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_token: Option<String> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_token = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            token: f_token,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/reload_player_response.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReloadPlaybackContext {
    pub reload_playback_params: Option<ReloadPlaybackParams>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl ReloadPlaybackContext {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.reload_playback_params {
            w.write_tag(1, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_reload_playback_params: Option<ReloadPlaybackParams> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_reload_playback_params =
                            Some(ReloadPlaybackParams::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            reload_playback_params: f_reload_playback_params,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/sabr_context_update.proto. Nested enums Scope/WritePolicy live in the enums module.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SabrContextUpdate {
    pub r#type: Option<i32>,
    pub scope: Option<SabrContextUpdateScope>,
    pub value: Option<Vec<u8>>,
    pub send_by_default: Option<bool>,
    pub write_policy: Option<SabrContextUpdateWritePolicy>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SabrContextUpdate {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.r#type {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.scope {
            w.write_tag(2, 0);
            w.write_enum(v);
        }
        if let Some(v) = &self.value {
            w.write_tag(3, 2);
            w.write_bytes(v);
        }
        if let Some(v) = self.send_by_default {
            w.write_tag(4, 0);
            w.write_bool(v);
        }
        if let Some(v) = self.write_policy {
            w.write_tag(5, 0);
            w.write_enum(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_type: Option<i32> = None;
        let mut f_scope: Option<SabrContextUpdateScope> = None;
        let mut f_value: Option<Vec<u8>> = None;
        let mut f_send_by_default: Option<bool> = None;
        let mut f_write_policy: Option<SabrContextUpdateWritePolicy> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_type = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        let v = r.read_varint()? as i32;
                        match SabrContextUpdateScope::from_value(v) {
                            Some(e) => f_scope = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        f_value = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        f_send_by_default = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        let v = r.read_varint()? as i32;
                        match SabrContextUpdateWritePolicy::from_value(v) {
                            Some(e) => f_write_policy = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            r#type: f_type,
            scope: f_scope,
            value: f_value,
            send_by_default: f_send_by_default,
            write_policy: f_write_policy,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/sabr_context_sending_policy.proto. All three lists are repeated INT32: the adapters encode them unpacked (ProtoAdapter.INT32.asRepeated(), no packed adapter anywhere in the proto set); the decoder here accepts BOTH unpacked and packed forms.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SabrContextSendingPolicy {
    pub start_policy: Vec<i32>,
    pub stop_policy: Vec<i32>,
    pub discard_policy: Vec<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SabrContextSendingPolicy {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.start_policy {
            w.write_tag(1, 0);
            w.write_int32(*e);
        }
        for e in &self.stop_policy {
            w.write_tag(2, 0);
            w.write_int32(*e);
        }
        for e in &self.discard_policy {
            w.write_tag(3, 0);
            w.write_int32(*e);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_start_policy: Vec<i32> = Vec::new();
        let mut f_stop_policy: Vec<i32> = Vec::new();
        let mut f_discard_policy: Vec<i32> = Vec::new();
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => match wt {
                    0 => f_start_policy.push(r.read_varint()? as i32),
                    2 => {
                        let sub_bytes = r.read_bytes()?;
                        let mut sub = WireReader::new(&sub_bytes);
                        while !sub.exhausted() {
                            f_start_policy.push(sub.read_varint()? as i32);
                        }
                    }
                    _ => {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                },
                2 => match wt {
                    0 => f_stop_policy.push(r.read_varint()? as i32),
                    2 => {
                        let sub_bytes = r.read_bytes()?;
                        let mut sub = WireReader::new(&sub_bytes);
                        while !sub.exhausted() {
                            f_stop_policy.push(sub.read_varint()? as i32);
                        }
                    }
                    _ => {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                },
                3 => match wt {
                    0 => f_discard_policy.push(r.read_varint()? as i32),
                    2 => {
                        let sub_bytes = r.read_bytes()?;
                        let mut sub = WireReader::new(&sub_bytes);
                        while !sub.exhausted() {
                            f_discard_policy.push(sub.read_varint()? as i32);
                        }
                    }
                    _ => {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                },
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            start_policy: f_start_policy,
            stop_policy: f_stop_policy,
            discard_policy: f_discard_policy,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/playback_start_policy.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackStartPolicy {
    pub start_min_readahead_policy: Option<ReadaheadPolicy>,
    pub resume_min_readahead_policy: Option<ReadaheadPolicy>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl PlaybackStartPolicy {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.start_min_readahead_policy {
            w.write_tag(1, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.resume_min_readahead_policy {
            w.write_tag(2, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_start_min_readahead_policy: Option<ReadaheadPolicy> = None;
        let mut f_resume_min_readahead_policy: Option<ReadaheadPolicy> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 2 {
                        f_start_min_readahead_policy =
                            Some(ReadaheadPolicy::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_resume_min_readahead_policy =
                            Some(ReadaheadPolicy::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            start_min_readahead_policy: f_start_min_readahead_policy,
            resume_min_readahead_policy: f_resume_min_readahead_policy,
            unknown_fields: unk,
        })
    }
}

/// PlaybackStartPolicy.ReadaheadPolicy in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReadaheadPolicy {
    pub min_bandwidth_bytes_per_sec: Option<i32>,
    pub min_readahead_ms: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl ReadaheadPolicy {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.min_bandwidth_bytes_per_sec {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.min_readahead_ms {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_min_bandwidth_bytes_per_sec: Option<i32> = None;
        let mut f_min_readahead_ms: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_min_bandwidth_bytes_per_sec = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_min_readahead_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            min_bandwidth_bytes_per_sec: f_min_bandwidth_bytes_per_sec,
            min_readahead_ms: f_min_readahead_ms,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/request_cancellation_policy.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RequestCancellationPolicy {
    pub n0: Option<i32>,
    pub items: Vec<Item>,
    pub jq: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl RequestCancellationPolicy {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.n0 {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        for e in &self.items {
            w.write_tag(2, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = self.jq {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_n0: Option<i32> = None;
        let mut f_items: Vec<Item> = Vec::new();
        let mut f_jq: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_n0 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_items.push(Item::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        f_jq = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            n0: f_n0,
            items: f_items,
            jq: f_jq,
            unknown_fields: unk,
        })
    }
}

/// RequestCancellationPolicy.Item in the original. Field names fR/NK are pre-obfuscated at source and carried as-is (snake_case transliteration: f_r, nk).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Item {
    pub f_r: Option<i32>,
    pub nk: Option<i32>,
    pub min_readahead_ms: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Item {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.f_r {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.nk {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.min_readahead_ms {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_f_r: Option<i32> = None;
        let mut f_nk: Option<i32> = None;
        let mut f_min_readahead_ms: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_f_r = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_nk = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        f_min_readahead_ms = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            f_r: f_f_r,
            nk: f_nk,
            min_readahead_ms: f_min_readahead_ms,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/stream_protection_status.proto. Codes 2 and 3 are the only values the request helper branches on.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamProtectionStatus {
    pub status: Option<i32>,
    pub field2: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl StreamProtectionStatus {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.status {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.field2 {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_status: Option<i32> = None;
        let mut f_field2: Option<i32> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        f_status = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_field2 = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                _ => {
                    r.skip(wt)?;
                    unk.extend_from_slice(&bytes[start..r.pos]);
                }
            }
        }
        Ok(Self {
            status: f_status,
            field2: f_field2,
            unknown_fields: unk,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::enums::StreamType;
    use super::super::messages_data::{DataParams, MediaPacket};
    use super::*;

    fn assert_round_trip<T: PartialEq + std::fmt::Debug>(
        message: T,
        encode: fn(&T) -> Vec<u8>,
        decode: fn(&[u8]) -> WireResult<T>,
    ) {
        let encoded = encode(&message);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(message, decoded);
        assert_eq!(encoded, encode(&decoded));
    }

    fn check<T: PartialEq + std::fmt::Debug>(
        fixture: &[u8],
        expected: T,
        decode: fn(&[u8]) -> WireResult<T>,
        encode: fn(&T) -> Vec<u8>,
    ) {
        let decoded = decode(fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, encode(&decoded).as_slice());
    }

    #[test]
    fn media_header_fixture() {
        // field 1 (header_id, varint): 0x08, 7.
        // field 2 (video_id, string): 0x12, len 6, "abc123".
        // field 3 (itag, varint): 0x18, 137 -> 0x89 0x01.
        // field 8 (is_init_seg, varint): tag = 8<<3 = 0x40, value 1.
        // field 9 (sequence_number, varint): tag = 9<<3 = 0x48, value 42 = 0x2A.
        // field 13 (format_id, message): tag = 13<<3|2 = 0x6A, len 3, FormatId{itag=137} = 08 89 01.
        // field 14 (content_length, varint): tag = 14<<3 = 0x70; 100000 = 32 + 13*128 + 6*16384 -> 0xA0 0x8D 0x06.
        let fixture: Vec<u8> = vec![
            0x08, 0x07, 0x12, 0x06, 0x61, 0x62, 0x63, 0x31, 0x32, 0x33, 0x18, 0x89, 0x01, 0x40,
            0x01, 0x48, 0x2A, 0x6A, 0x03, 0x08, 0x89, 0x01, 0x70, 0xA0, 0x8D, 0x06,
        ];
        let expected = MediaHeader {
            header_id: Some(7),
            video_id: Some("abc123".to_string()),
            itag: Some(137),
            is_init_seg: Some(true),
            sequence_number: Some(42),
            format_id: Some(FormatId {
                itag: Some(137),
                ..Default::default()
            }),
            content_length: Some(100000),
            ..Default::default()
        };
        let decoded = MediaHeader::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn sabr_error_fixture() {
        // field 1 (type, string): 0x0A, len 10, "test_error".
        // field 2 (code, varint): 0x10; 404 = 20 + 3*128 -> 0x94 0x03.
        let fixture: Vec<u8> = vec![
            0x0A, 0x0A, 0x74, 0x65, 0x73, 0x74, 0x5F, 0x65, 0x72, 0x72, 0x6F, 0x72, 0x10, 0x94,
            0x03,
        ];
        let expected = SabrError {
            r#type: Some("test_error".to_string()),
            code: Some(404),
            ..Default::default()
        };
        let decoded = SabrError::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn sabr_redirect_fixture() {
        // field 1 (url, string): 0x0A, len 21, "https://example.com/r".
        let fixture: Vec<u8> = vec![
            0x0A, 0x15, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x65, 0x78, 0x61, 0x6D,
            0x70, 0x6C, 0x65, 0x2E, 0x63, 0x6F, 0x6D, 0x2F, 0x72,
        ];
        let expected = SabrRedirect {
            url: Some("https://example.com/r".to_string()),
            ..Default::default()
        };
        let decoded = SabrRedirect::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn next_request_policy_fixture() {
        // field 1 (target_audio_readahead_ms): 0x08; 1000 = 104 + 7*128 -> 0xE8 0x07.
        // field 2 (target_video_readahead_ms): 0x10; 2000 = 80 + 15*128 -> 0xD0 0x0F.
        // field 4 (backoff_time_ms): tag = 4<<3 = 0x20; 500 = 116 + 3*128 -> 0xF4 0x03.
        // field 7 (playback_cookie, message): tag = 7<<3|2 = 0x3A, len 7:
        //   PlaybackCookie{ field1=3 -> 08 03; field 7 (video_fmt): tag 0x3A, len 3, FormatId{itag=137} = 08 89 01 }.
        // field 8 (video_id, string): tag = 8<<3|2 = 0x42, len 3, "vid".
        let fixture: Vec<u8> = vec![
            0x08, 0xE8, 0x07, 0x10, 0xD0, 0x0F, 0x20, 0xF4, 0x03, 0x3A, 0x07, 0x08, 0x03, 0x3A,
            0x03, 0x08, 0x89, 0x01, 0x42, 0x03, 0x76, 0x69, 0x64,
        ];
        let expected = NextRequestPolicy {
            target_audio_readahead_ms: Some(1000),
            target_video_readahead_ms: Some(2000),
            backoff_time_ms: Some(500),
            playback_cookie: Some(PlaybackCookie {
                field1: Some(3),
                video_fmt: Some(FormatId {
                    itag: Some(137),
                    ..Default::default()
                }),
                ..Default::default()
            }),
            video_id: Some("vid".to_string()),
            ..Default::default()
        };
        let decoded = NextRequestPolicy::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn sabr_context_update_fixture() {
        // field 1 (type): 0x08, 5. field 2 (scope enum): 0x10, 1 = SABR_CONTEXT_SCOPE_PLAYBACK.
        // field 3 (value, bytes): 0x1A, len 2, 09 08. field 4 (send_by_default): 0x20, 1.
        // field 5 (write_policy enum): 0x28, 1 = SABR_CONTEXT_WRITE_POLICY_OVERWRITE.
        let fixture: Vec<u8> = vec![
            0x08, 0x05, 0x10, 0x01, 0x1A, 0x02, 0x09, 0x08, 0x20, 0x01, 0x28, 0x01,
        ];
        let expected = SabrContextUpdate {
            r#type: Some(5),
            scope: Some(SabrContextUpdateScope::SabrContextScopePlayback),
            value: Some(vec![0x09, 0x08]),
            send_by_default: Some(true),
            write_policy: Some(SabrContextUpdateWritePolicy::SabrContextWritePolicyOverwrite),
            ..Default::default()
        };
        let decoded = SabrContextUpdate::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn format_initialization_metadata_fixture() {
        // field 1 (video_id, string): 0x0A, len 4, "v123".
        // field 2 (format_id, message): 0x12, len 3, FormatId{itag=140} = 08 8C 01 (140 = 12 + 1*128).
        // field 5 (mime_type, string): tag = 5<<3|2 = 0x2A, len 9, "video/mp4".
        // field 6 (init_range, message): tag = 6<<3|2 = 0x32, len 4:
        //   Range{ field 3 (start): 0x18, 0; field 4 (end): 0x20, 99 = 0x63 }.
        // field 9 (duration_ms): tag = 9<<3 = 0x48; 60000 = 96 + 212*128... varint:
        //   60000 = 0b1110101001100000 -> groups 1100000, 1010100, 11 -> 0xE0 0xD4 0x03.
        let fixture: Vec<u8> = vec![
            0x0A, 0x04, 0x76, 0x31, 0x32, 0x33, 0x12, 0x03, 0x08, 0x8C, 0x01, 0x2A, 0x09, 0x76,
            0x69, 0x64, 0x65, 0x6F, 0x2F, 0x6D, 0x70, 0x34, 0x32, 0x04, 0x18, 0x00, 0x20, 0x63,
            0x48, 0xE0, 0xD4, 0x03,
        ];
        let expected = FormatInitializationMetadata {
            video_id: Some("v123".to_string()),
            format_id: Some(FormatId {
                itag: Some(140),
                ..Default::default()
            }),
            mime_type: Some("video/mp4".to_string()),
            init_range: Some(Range {
                start: Some(0),
                end: Some(99),
                ..Default::default()
            }),
            duration_ms: Some(60000),
            ..Default::default()
        };
        let decoded = FormatInitializationMetadata::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    #[test]
    fn unknown_fields_survive_byte_exact() {
        // FormatId{itag=137} (08 89 01), then two fields this schema does not know:
        // field 99 (varint): tag varint = 99<<3 = 792 = 24 + 6*128 -> 0x98 0x06, value 42 = 0x2A.
        // field 50 (length-delimited): tag = 50<<3|2 = 402 = 18 + 3*128 -> 0x92 0x03, len 2, "zz".
        let fixture: Vec<u8> = vec![
            0x08, 0x89, 0x01, 0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A,
        ];
        let decoded = FormatId::decode(&fixture).unwrap();
        assert_eq!(Some(137), decoded.itag);
        assert_eq!(
            vec![0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A],
            decoded.unknown_fields
        );
        // Byte-exact round trip: known fields first (ascending), unknown bytes appended verbatim.
        assert_eq!(fixture, decoded.encode());
        // Equality mirrors Square Wire: unknownFields participate (by content).
        let expected = FormatId {
            itag: Some(137),
            unknown_fields: vec![0x98, 0x06, 0x2A, 0x92, 0x03, 0x02, 0x7A, 0x7A],
            ..Default::default()
        };
        assert_eq!(expected, decoded);
    }

    #[test]
    fn unknown_enum_value_decodes_to_null_and_is_preserved() {
        // MediaHeader field 7 (compression enum): tag = 7<<3 = 0x38, value 99 (not a known Compression).
        // K7-A2 rule (enums module): unknown enum value -> null field, but
        // the raw bytes are PRESERVED via unknownFields (the original's
        // Square Wire behaviour) and re-emitted on encode. This test
        // replaces the pre-K7 "dropped" expectation, which enshrined
        // the proven-wrong behaviour.
        let decoded = MediaHeader::decode(&[0x38, 0x63]).unwrap();
        assert_eq!(None, decoded.compression);
        assert_eq!(vec![0x38, 0x63], decoded.unknown_fields);
        assert_eq!(vec![0x38, 0x63], decoded.encode());
    }

    #[test]
    fn response_messages_round_trip() {
        assert_round_trip(
            PlaybackCookie {
                field1: Some(1),
                field2: Some(2),
                video_fmt: Some(FormatId {
                    itag: Some(137),
                    ..Default::default()
                }),
                audio_fmt: Some(FormatId {
                    itag: Some(251),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PlaybackCookie::encode,
            PlaybackCookie::decode,
        );
        assert_round_trip(
            ReloadPlaybackParams {
                token: Some("tok".to_string()),
                ..Default::default()
            },
            ReloadPlaybackParams::encode,
            ReloadPlaybackParams::decode,
        );
        assert_round_trip(
            ReloadPlaybackContext {
                reload_playback_params: Some(ReloadPlaybackParams {
                    token: Some("tok2".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ReloadPlaybackContext::encode,
            ReloadPlaybackContext::decode,
        );
        assert_round_trip(
            SabrContextSendingPolicy {
                start_policy: vec![1, 2],
                stop_policy: vec![3],
                discard_policy: vec![4, 5, 6],
                ..Default::default()
            },
            SabrContextSendingPolicy::encode,
            SabrContextSendingPolicy::decode,
        );
        assert_round_trip(
            PlaybackStartPolicy {
                start_min_readahead_policy: Some(ReadaheadPolicy {
                    min_bandwidth_bytes_per_sec: Some(1000),
                    min_readahead_ms: Some(2000),
                    ..Default::default()
                }),
                resume_min_readahead_policy: Some(ReadaheadPolicy {
                    min_bandwidth_bytes_per_sec: Some(3000),
                    min_readahead_ms: Some(4000),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PlaybackStartPolicy::encode,
            PlaybackStartPolicy::decode,
        );
        assert_round_trip(
            RequestCancellationPolicy {
                n0: Some(1),
                items: vec![Item {
                    f_r: Some(2),
                    nk: Some(3),
                    min_readahead_ms: Some(4000),
                    ..Default::default()
                }],
                jq: Some(5),
                ..Default::default()
            },
            RequestCancellationPolicy::encode,
            RequestCancellationPolicy::decode,
        );
        assert_round_trip(
            StreamProtectionStatus {
                status: Some(3),
                field2: Some(1),
                ..Default::default()
            },
            StreamProtectionStatus::encode,
            StreamProtectionStatus::decode,
        );
        assert_round_trip(
            MediaHeader {
                header_id: Some(4_000_000_000i64 as i32),
                video_id: Some("v".to_string()),
                itag: Some(251),
                lmt: Some(123),
                xtags: Some("x".to_string()),
                start_data_range: Some(55),
                compression: Some(MediaHeaderCompression::Gzip),
                is_init_seg: Some(false),
                sequence_number: Some(9),
                field10: Some(10),
                start_ms: Some(11),
                duration_ms: Some(12),
                format_id: Some(FormatId {
                    itag: Some(251),
                    ..Default::default()
                }),
                content_length: Some(999),
                time_range: Some(TimeRange {
                    start: Some(1),
                    duration: Some(2),
                    timescale: Some(3),
                    ..Default::default()
                }),
                ..Default::default()
            },
            MediaHeader::encode,
            MediaHeader::decode,
        );
    }

    #[test]
    fn sabr_context_sending_policy_packed_decode() {
        // Packed form of start_policy = [1, 2]: tag = 1<<3|2 = 0x0A, len 2, varints 01 02.
        let decoded = SabrContextSendingPolicy::decode(&[0x0A, 0x02, 0x01, 0x02]).unwrap();
        assert_eq!(vec![1, 2], decoded.start_policy);
        assert!(decoded.stop_policy.is_empty());
        // Encoder emits unpacked: 0x08 01 0x08 02.
        assert_eq!(vec![0x08, 0x01, 0x08, 0x02], decoded.encode());
    }

    // K7-A2: unknown enum values are PRESERVED through unknownFields
    // (the original's Square Wire behaviour, RE phase-3 E8) — the field
    // decodes to null but the raw bytes round-trip losslessly.
    #[test]
    fn unknown_enum_value_is_preserved_singular() {
        // MediaPacket.streamType (field 1) with the unassigned value 99.
        let bytes: Vec<u8> = vec![0x08, 0x63];
        let decoded = MediaPacket::decode(&bytes).unwrap();
        assert_eq!(None, decoded.stream_type);
        assert_eq!(bytes, decoded.unknown_fields);
        assert_eq!(bytes, decoded.encode());
        // And a known value still decodes to its constant.
        let known = MediaPacket::decode(&[0x08, 0x01]).unwrap();
        assert_eq!(Some(StreamType::Video), known.stream_type);
    }

    #[test]
    fn unknown_enum_values_are_preserved_repeated() {
        // DataParams.selectStreamTypes (field 7), unpacked form.
        let unpacked: Vec<u8> = vec![0x38, 0x63];
        let decoded_unpacked = DataParams::decode(&unpacked).unwrap();
        assert_eq!(
            Vec::<StreamType>::new(),
            decoded_unpacked.select_stream_types
        );
        assert_eq!(unpacked, decoded_unpacked.encode());

        // Packed form: the unknown element is re-emitted as an unpacked
        // element in unknownFields (wire-equivalent), so the value
        // survives the round-trip.
        let packed: Vec<u8> = vec![0x3A, 0x01, 0x63];
        let decoded_packed = DataParams::decode(&packed).unwrap();
        assert_eq!(Vec::<StreamType>::new(), decoded_packed.select_stream_types);
        assert_eq!(unpacked, decoded_packed.encode());
        assert_eq!(
            decoded_packed,
            DataParams::decode(&decoded_packed.encode()).unwrap()
        );

        // A known packed element still decodes to its constant.
        let known_packed = DataParams::decode(&[0x3A, 0x01, 0x01]).unwrap();
        assert_eq!(vec![StreamType::Video], known_packed.select_stream_types);
    }

    #[test]
    fn playback_cookie_fixture() {
        // Inventory: 1 field1, 2 field2 INT32; 7 video_fmt FormatId; 8 audio_fmt FormatId.
        // f7 tag = 7<<3|2 = 0x3A len 3 (FormatId{137}); f8 tag = 8<<3|2 = 0x42 len 3 (FormatId{251}).
        let fixture: Vec<u8> = vec![
            0x08, 0x01, 0x10, 0x02, 0x3A, 0x03, 0x08, 0x89, 0x01, 0x42, 0x03, 0x08, 0xFB, 0x01,
        ];
        check(
            &fixture,
            PlaybackCookie {
                field1: Some(1),
                field2: Some(2),
                video_fmt: Some(FormatId {
                    itag: Some(137),
                    ..Default::default()
                }),
                audio_fmt: Some(FormatId {
                    itag: Some(251),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PlaybackCookie::decode,
            PlaybackCookie::encode,
        );
    }

    #[test]
    fn reload_playback_params_fixture() {
        // Inventory: 1 token STRING — the only field.
        let fixture: Vec<u8> = vec![0x0A, 0x03, 0x74, 0x6F, 0x6B];
        check(
            &fixture,
            ReloadPlaybackParams {
                token: Some("tok".to_string()),
                ..Default::default()
            },
            ReloadPlaybackParams::decode,
            ReloadPlaybackParams::encode,
        );
    }

    #[test]
    fn reload_playback_context_fixture() {
        // Inventory: 1 reload_playback_params ReloadPlaybackParams.
        // Inner len 6: ReloadPlaybackParams{"tok2"} = 0A 04 74 6F 6B 32.
        let fixture: Vec<u8> = vec![0x0A, 0x06, 0x0A, 0x04, 0x74, 0x6F, 0x6B, 0x32];
        check(
            &fixture,
            ReloadPlaybackContext {
                reload_playback_params: Some(ReloadPlaybackParams {
                    token: Some("tok2".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            ReloadPlaybackContext::decode,
            ReloadPlaybackContext::encode,
        );
    }

    #[test]
    fn sabr_context_sending_policy_fixture() {
        // Inventory: 1 start_policy, 2 stop_policy, 3 discard_policy — all
        // List<Integer> repeated, encoded UNPACKED (one tag per element).
        let fixture: Vec<u8> = vec![
            0x08, 0x01, 0x08, 0x02, 0x10, 0x03, 0x18, 0x04, 0x18, 0x05, 0x18, 0x06,
        ];
        check(
            &fixture,
            SabrContextSendingPolicy {
                start_policy: vec![1, 2],
                stop_policy: vec![3],
                discard_policy: vec![4, 5, 6],
                ..Default::default()
            },
            SabrContextSendingPolicy::decode,
            SabrContextSendingPolicy::encode,
        );
    }

    #[test]
    fn readahead_policy_fixture() {
        // Inventory (PlaybackStartPolicy.ReadaheadPolicy): 1 min_bandwidth_bytes_per_sec,
        // 2 min_readahead_ms INT32. 1000 -> E8 07; 2000 -> D0 0F.
        let fixture: Vec<u8> = vec![0x08, 0xE8, 0x07, 0x10, 0xD0, 0x0F];
        check(
            &fixture,
            ReadaheadPolicy {
                min_bandwidth_bytes_per_sec: Some(1000),
                min_readahead_ms: Some(2000),
                ..Default::default()
            },
            ReadaheadPolicy::decode,
            ReadaheadPolicy::encode,
        );
    }

    #[test]
    fn playback_start_policy_fixture() {
        // Inventory: 1 start_min_readahead_policy, 2 resume_min_readahead_policy.
        // Inner policies len 6 each: {1000,2000} = 08 E8 07 10 D0 0F;
        // {3000,4000} = 08 B8 17 10 A0 1F (3000 = 56 + 23*128; 4000 = 32 + 31*128).
        let fixture: Vec<u8> = vec![
            0x0A, 0x06, 0x08, 0xE8, 0x07, 0x10, 0xD0, 0x0F, 0x12, 0x06, 0x08, 0xB8, 0x17, 0x10,
            0xA0, 0x1F,
        ];
        check(
            &fixture,
            PlaybackStartPolicy {
                start_min_readahead_policy: Some(ReadaheadPolicy {
                    min_bandwidth_bytes_per_sec: Some(1000),
                    min_readahead_ms: Some(2000),
                    ..Default::default()
                }),
                resume_min_readahead_policy: Some(ReadaheadPolicy {
                    min_bandwidth_bytes_per_sec: Some(3000),
                    min_readahead_ms: Some(4000),
                    ..Default::default()
                }),
                ..Default::default()
            },
            PlaybackStartPolicy::decode,
            PlaybackStartPolicy::encode,
        );
    }

    #[test]
    fn request_cancellation_item_fixture() {
        // Inventory (RequestCancellationPolicy.Item): 1 fR, 2 NK, 3 minReadaheadMs INT32.
        // 4000 -> A0 1F.
        let fixture: Vec<u8> = vec![0x08, 0x02, 0x10, 0x03, 0x18, 0xA0, 0x1F];
        check(
            &fixture,
            Item {
                f_r: Some(2),
                nk: Some(3),
                min_readahead_ms: Some(4000),
                ..Default::default()
            },
            Item::decode,
            Item::encode,
        );
    }

    #[test]
    fn request_cancellation_policy_fixture() {
        // Inventory: 1 N0 INT32; 2 items List<Item>; 3 jq INT32.
        // Item len 7 (see request_cancellation_item_fixture).
        let fixture: Vec<u8> = vec![
            0x08, 0x01, 0x12, 0x07, 0x08, 0x02, 0x10, 0x03, 0x18, 0xA0, 0x1F, 0x18, 0x05,
        ];
        check(
            &fixture,
            RequestCancellationPolicy {
                n0: Some(1),
                items: vec![Item {
                    f_r: Some(2),
                    nk: Some(3),
                    min_readahead_ms: Some(4000),
                    ..Default::default()
                }],
                jq: Some(5),
                ..Default::default()
            },
            RequestCancellationPolicy::decode,
            RequestCancellationPolicy::encode,
        );
    }

    #[test]
    fn stream_protection_status_fixture() {
        // Inventory: 1 status INT32, 2 field2 INT32.
        let fixture: Vec<u8> = vec![0x08, 0x03, 0x10, 0x01];
        check(
            &fixture,
            StreamProtectionStatus {
                status: Some(3),
                field2: Some(1),
                ..Default::default()
            },
            StreamProtectionStatus::decode,
            StreamProtectionStatus::encode,
        );
    }
}
