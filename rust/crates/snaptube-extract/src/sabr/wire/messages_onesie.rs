//! SABR onesie wire messages (port of `SabrMessagesOnesie.kt`, Wave K4a
//! hand-written Square Wire codecs for the SABR proto schema,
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
    CryptoParamsCompressionType, OnesieHeaderType, OnesieProxyStatus, OnesieRequestTarget, SabrEnum,
};
use super::messages_common::HttpHeader;
use super::messages_request::{BufferedRange, ClientAbrState, StreamerContext};
use super::messages_response::ReloadPlaybackParams;

/// video_streaming/onesie_request.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnesieRequest {
    pub urls: Vec<String>,
    pub client_abr_state: Option<ClientAbrState>,
    pub innertube_request: Option<InnertubeRequest>,
    pub onesie_ustreamer_config: Option<Vec<u8>>,
    pub max_vp9_height: Option<i32>,
    pub client_display_height: Option<i32>,
    pub streamer_context: Option<StreamerContext>,
    pub request_target: Option<OnesieRequestTarget>,
    pub buffered_ranges: Vec<BufferedRange>,
    pub reload_playback_params: Option<ReloadPlaybackParams>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl OnesieRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.urls {
            w.write_tag(1, 2);
            w.write_string(e);
        }
        if let Some(v) = &self.client_abr_state {
            w.write_tag(2, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.innertube_request {
            w.write_tag(3, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.onesie_ustreamer_config {
            w.write_tag(4, 2);
            w.write_bytes(v);
        }
        if let Some(v) = self.max_vp9_height {
            w.write_tag(5, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.client_display_height {
            w.write_tag(6, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.streamer_context {
            w.write_tag(10, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = self.request_target {
            w.write_tag(13, 0);
            w.write_enum(v);
        }
        for e in &self.buffered_ranges {
            w.write_tag(14, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = &self.reload_playback_params {
            w.write_tag(15, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_urls: Vec<String> = Vec::new();
        let mut f_client_abr_state: Option<ClientAbrState> = None;
        let mut f_innertube_request: Option<InnertubeRequest> = None;
        let mut f_onesie_ustreamer_config: Option<Vec<u8>> = None;
        let mut f_max_vp9_height: Option<i32> = None;
        let mut f_client_display_height: Option<i32> = None;
        let mut f_streamer_context: Option<StreamerContext> = None;
        let mut f_request_target: Option<OnesieRequestTarget> = None;
        let mut f_buffered_ranges: Vec<BufferedRange> = Vec::new();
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
                        f_urls.push(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_client_abr_state = Some(ClientAbrState::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        f_innertube_request = Some(InnertubeRequest::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        f_onesie_ustreamer_config = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        f_max_vp9_height = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        f_client_display_height = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                10 => {
                    if wt == 2 {
                        f_streamer_context = Some(StreamerContext::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                13 => {
                    if wt == 0 {
                        let v = r.read_varint()? as i32;
                        match OnesieRequestTarget::from_value(v) {
                            Some(e) => f_request_target = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                14 => {
                    if wt == 2 {
                        f_buffered_ranges.push(BufferedRange::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                15 => {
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
            urls: f_urls,
            client_abr_state: f_client_abr_state,
            innertube_request: f_innertube_request,
            onesie_ustreamer_config: f_onesie_ustreamer_config,
            max_vp9_height: f_max_vp9_height,
            client_display_height: f_client_display_height,
            streamer_context: f_streamer_context,
            request_target: f_request_target,
            buffered_ranges: f_buffered_ranges,
            reload_playback_params: f_reload_playback_params,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/innertube_request.proto. Schema only: no encryption implementation exists in the original sources in scope (EXTRACTOR-RE.md s5.2).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InnertubeRequest {
    pub context: Option<Vec<u8>>,
    pub encrypted_onesie_innertube_request: Option<Vec<u8>>,
    pub encrypted_client_key: Option<Vec<u8>>,
    pub iv: Option<Vec<u8>>,
    pub hmac: Option<Vec<u8>>,
    pub reverse_proxy_config: Option<String>,
    pub serialize_response_as_json: Option<bool>,
    pub enable_ad_placements_preroll: Option<bool>,
    pub enable_compression: Option<bool>,
    pub ustreamer_flags: Option<UstreamerFlags>,
    pub unencrypted_onesie_innertube_request: Option<Vec<u8>>,
    pub use_jsonformatter_to_parse_player_response: Option<bool>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl InnertubeRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.context {
            w.write_tag(1, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.encrypted_onesie_innertube_request {
            w.write_tag(2, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.encrypted_client_key {
            w.write_tag(5, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.iv {
            w.write_tag(6, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.hmac {
            w.write_tag(7, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.reverse_proxy_config {
            w.write_tag(9, 2);
            w.write_string(v);
        }
        if let Some(v) = self.serialize_response_as_json {
            w.write_tag(10, 0);
            w.write_bool(v);
        }
        if let Some(v) = self.enable_ad_placements_preroll {
            w.write_tag(13, 0);
            w.write_bool(v);
        }
        if let Some(v) = self.enable_compression {
            w.write_tag(14, 0);
            w.write_bool(v);
        }
        if let Some(v) = &self.ustreamer_flags {
            w.write_tag(15, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.unencrypted_onesie_innertube_request {
            w.write_tag(16, 2);
            w.write_bytes(v);
        }
        if let Some(v) = self.use_jsonformatter_to_parse_player_response {
            w.write_tag(17, 0);
            w.write_bool(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_context: Option<Vec<u8>> = None;
        let mut f_encrypted_onesie_innertube_request: Option<Vec<u8>> = None;
        let mut f_encrypted_client_key: Option<Vec<u8>> = None;
        let mut f_iv: Option<Vec<u8>> = None;
        let mut f_hmac: Option<Vec<u8>> = None;
        let mut f_reverse_proxy_config: Option<String> = None;
        let mut f_serialize_response_as_json: Option<bool> = None;
        let mut f_enable_ad_placements_preroll: Option<bool> = None;
        let mut f_enable_compression: Option<bool> = None;
        let mut f_ustreamer_flags: Option<UstreamerFlags> = None;
        let mut f_unencrypted_onesie_innertube_request: Option<Vec<u8>> = None;
        let mut f_use_jsonformatter_to_parse_player_response: Option<bool> = None;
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
                        f_context = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        f_encrypted_onesie_innertube_request = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        f_encrypted_client_key = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 2 {
                        f_iv = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 2 {
                        f_hmac = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                9 => {
                    if wt == 2 {
                        f_reverse_proxy_config = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                10 => {
                    if wt == 0 {
                        f_serialize_response_as_json = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                13 => {
                    if wt == 0 {
                        f_enable_ad_placements_preroll = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                14 => {
                    if wt == 0 {
                        f_enable_compression = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                15 => {
                    if wt == 2 {
                        f_ustreamer_flags = Some(UstreamerFlags::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                16 => {
                    if wt == 2 {
                        f_unencrypted_onesie_innertube_request = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                17 => {
                    if wt == 0 {
                        f_use_jsonformatter_to_parse_player_response = Some(r.read_varint()? != 0);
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
            context: f_context,
            encrypted_onesie_innertube_request: f_encrypted_onesie_innertube_request,
            encrypted_client_key: f_encrypted_client_key,
            iv: f_iv,
            hmac: f_hmac,
            reverse_proxy_config: f_reverse_proxy_config,
            serialize_response_as_json: f_serialize_response_as_json,
            enable_ad_placements_preroll: f_enable_ad_placements_preroll,
            enable_compression: f_enable_compression,
            ustreamer_flags: f_ustreamer_flags,
            unencrypted_onesie_innertube_request: f_unencrypted_onesie_innertube_request,
            use_jsonformatter_to_parse_player_response:
                f_use_jsonformatter_to_parse_player_response,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/innertube_request.proto. Tag 2 is the only field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UstreamerFlags {
    pub send_video_playback_config: Option<bool>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl UstreamerFlags {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.send_video_playback_config {
            w.write_tag(2, 0);
            w.write_bool(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_send_video_playback_config: Option<bool> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                2 => {
                    if wt == 0 {
                        f_send_video_playback_config = Some(r.read_varint()? != 0);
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
            send_video_playback_config: f_send_video_playback_config,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/onesie_innertube_request.proto - the plaintext payload carried (encrypted) inside InnertubeRequest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnesieInnertubeRequest {
    pub url: Option<String>,
    pub headers: Vec<HttpHeader>,
    pub body: Option<String>,
    pub proxied_by_trusted_bandaid: Option<bool>,
    pub skip_response_encryption: Option<bool>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl OnesieInnertubeRequest {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.url {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        for e in &self.headers {
            w.write_tag(2, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = &self.body {
            w.write_tag(3, 2);
            w.write_string(v);
        }
        if let Some(v) = self.proxied_by_trusted_bandaid {
            w.write_tag(4, 0);
            w.write_bool(v);
        }
        if let Some(v) = self.skip_response_encryption {
            w.write_tag(6, 0);
            w.write_bool(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_url: Option<String> = None;
        let mut f_headers: Vec<HttpHeader> = Vec::new();
        let mut f_body: Option<String> = None;
        let mut f_proxied_by_trusted_bandaid: Option<bool> = None;
        let mut f_skip_response_encryption: Option<bool> = None;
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
                2 => {
                    if wt == 2 {
                        f_headers.push(HttpHeader::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        f_body = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        f_proxied_by_trusted_bandaid = Some(r.read_varint()? != 0);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        f_skip_response_encryption = Some(r.read_varint()? != 0);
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
            headers: f_headers,
            body: f_body,
            proxied_by_trusted_bandaid: f_proxied_by_trusted_bandaid,
            skip_response_encryption: f_skip_response_encryption,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/onesie_header.proto. last_modified is UINT64 (adapter), expected_media_size_bytes is signed INT64.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnesieHeader {
    pub r#type: Option<OnesieHeaderType>,
    pub video_id: Option<String>,
    pub itag: Option<String>,
    pub crypto_params: Option<CryptoParams>,
    pub last_modified: Option<i64>,
    pub expected_media_size_bytes: Option<i64>,
    pub restricted_formats: Vec<String>,
    pub xtags: Option<String>,
    pub sequence_number: Option<i64>,
    pub field23: Option<UnknownMessage1>,
    pub field34: Option<UnknownMessage2>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl OnesieHeader {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.r#type {
            w.write_tag(1, 0);
            w.write_enum(v);
        }
        if let Some(v) = &self.video_id {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.itag {
            w.write_tag(3, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.crypto_params {
            w.write_tag(4, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = self.last_modified {
            w.write_tag(5, 0);
            w.write_uint64(v);
        }
        if let Some(v) = self.expected_media_size_bytes {
            w.write_tag(7, 0);
            w.write_int64(v);
        }
        for e in &self.restricted_formats {
            w.write_tag(11, 2);
            w.write_string(e);
        }
        if let Some(v) = &self.xtags {
            w.write_tag(15, 2);
            w.write_string(v);
        }
        if let Some(v) = self.sequence_number {
            w.write_tag(18, 0);
            w.write_int64(v);
        }
        if let Some(v) = &self.field23 {
            w.write_tag(23, 2);
            w.write_message(&v.encode());
        }
        if let Some(v) = &self.field34 {
            w.write_tag(34, 2);
            w.write_message(&v.encode());
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_type: Option<OnesieHeaderType> = None;
        let mut f_video_id: Option<String> = None;
        let mut f_itag: Option<String> = None;
        let mut f_crypto_params: Option<CryptoParams> = None;
        let mut f_last_modified: Option<i64> = None;
        let mut f_expected_media_size_bytes: Option<i64> = None;
        let mut f_restricted_formats: Vec<String> = Vec::new();
        let mut f_xtags: Option<String> = None;
        let mut f_sequence_number: Option<i64> = None;
        let mut f_field23: Option<UnknownMessage1> = None;
        let mut f_field34: Option<UnknownMessage2> = None;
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
                        let v = r.read_varint()? as i32;
                        match OnesieHeaderType::from_value(v) {
                            Some(e) => f_type = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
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
                    if wt == 2 {
                        f_itag = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        f_crypto_params = Some(CryptoParams::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        f_last_modified = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                7 => {
                    if wt == 0 {
                        f_expected_media_size_bytes = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                11 => {
                    if wt == 2 {
                        f_restricted_formats.push(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                15 => {
                    if wt == 2 {
                        f_xtags = Some(r.read_string()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                18 => {
                    if wt == 0 {
                        f_sequence_number = Some(r.read_varint()? as i64);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                23 => {
                    if wt == 2 {
                        f_field23 = Some(UnknownMessage1::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                34 => {
                    if wt == 2 {
                        f_field34 = Some(UnknownMessage2::decode(&r.read_bytes()?)?);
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
            video_id: f_video_id,
            itag: f_itag,
            crypto_params: f_crypto_params,
            last_modified: f_last_modified,
            expected_media_size_bytes: f_expected_media_size_bytes,
            restricted_formats: f_restricted_formats,
            xtags: f_xtags,
            sequence_number: f_sequence_number,
            field23: f_field23,
            field34: f_field34,
            unknown_fields: unk,
        })
    }
}

/// OnesieHeader.UnknownMessage1 in the original: tag 2 is the only field.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnknownMessage1 {
    pub video_id: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl UnknownMessage1 {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.video_id {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_video_id: Option<String> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                2 => {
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
            video_id: f_video_id,
            unknown_fields: unk,
        })
    }
}

/// OnesieHeader.UnknownMessage2 in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UnknownMessage2 {
    pub itag_denylist: Vec<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl UnknownMessage2 {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.itag_denylist {
            w.write_tag(1, 2);
            w.write_string(e);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_itag_denylist: Vec<String> = Vec::new();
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
                        f_itag_denylist.push(r.read_string()?);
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
            itag_denylist: f_itag_denylist,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/crypto_params.proto. Nested enum CompressionType (VAL_0/VAL_1/VAL_2, names already lost at source) lives in the enums module.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CryptoParams {
    pub hmac: Option<Vec<u8>>,
    pub iv: Option<Vec<u8>>,
    pub compression_type: Option<CryptoParamsCompressionType>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl CryptoParams {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.hmac {
            w.write_tag(4, 2);
            w.write_bytes(v);
        }
        if let Some(v) = &self.iv {
            w.write_tag(5, 2);
            w.write_bytes(v);
        }
        if let Some(v) = self.compression_type {
            w.write_tag(6, 0);
            w.write_enum(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_hmac: Option<Vec<u8>> = None;
        let mut f_iv: Option<Vec<u8>> = None;
        let mut f_compression_type: Option<CryptoParamsCompressionType> = None;
        while !r.exhausted() {
            let start = r.pos;
            let raw_tag = r.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                4 => {
                    if wt == 2 {
                        f_hmac = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        f_iv = Some(r.read_bytes()?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        let v = r.read_varint()? as i32;
                        match CryptoParamsCompressionType::from_value(v) {
                            Some(e) => f_compression_type = Some(e),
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
            hmac: f_hmac,
            iv: f_iv,
            compression_type: f_compression_type,
            unknown_fields: unk,
        })
    }
}

/// video_streaming/onesie_innertube_response.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct OnesieInnertubeResponse {
    pub onesie_proxy_status: Option<OnesieProxyStatus>,
    pub http_status: Option<i32>,
    pub headers: Vec<HttpHeader>,
    pub body: Option<Vec<u8>>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields. Compared by content in the derived PartialEq, mirroring Square Wire, whose Message.equals includes unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl OnesieInnertubeResponse {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.onesie_proxy_status {
            w.write_tag(1, 0);
            w.write_enum(v);
        }
        if let Some(v) = self.http_status {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        for e in &self.headers {
            w.write_tag(3, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = &self.body {
            w.write_tag(4, 2);
            w.write_bytes(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut r = WireReader::new(bytes);
        let mut unk: Vec<u8> = Vec::new();
        let mut f_onesie_proxy_status: Option<OnesieProxyStatus> = None;
        let mut f_http_status: Option<i32> = None;
        let mut f_headers: Vec<HttpHeader> = Vec::new();
        let mut f_body: Option<Vec<u8>> = None;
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
                        let v = r.read_varint()? as i32;
                        match OnesieProxyStatus::from_value(v) {
                            Some(e) => f_onesie_proxy_status = Some(e),
                            None => unk.extend_from_slice(&bytes[start..r.pos]),
                        }
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        f_http_status = Some(r.read_varint()? as i32);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        f_headers.push(HttpHeader::decode(&r.read_bytes()?)?);
                    } else {
                        r.skip(wt)?;
                        unk.extend_from_slice(&bytes[start..r.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        f_body = Some(r.read_bytes()?);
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
            onesie_proxy_status: f_onesie_proxy_status,
            http_status: f_http_status,
            headers: f_headers,
            body: f_body,
            unknown_fields: unk,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::messages_common::FormatId;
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
    fn onesie_messages_round_trip() {
        assert_round_trip(
            OnesieRequest {
                urls: vec!["https://example.com/watch".to_string()],
                client_abr_state: Some(ClientAbrState {
                    sticky_resolution: Some(720),
                    ..Default::default()
                }),
                innertube_request: Some(InnertubeRequest {
                    context: Some(vec![0x01]),
                    encrypted_onesie_innertube_request: Some(vec![0x02, 0x03]),
                    encrypted_client_key: Some(vec![0x04]),
                    iv: Some(vec![0x05]),
                    hmac: Some(vec![0x06]),
                    reverse_proxy_config: Some("rpc".to_string()),
                    serialize_response_as_json: Some(true),
                    enable_ad_placements_preroll: Some(false),
                    enable_compression: Some(true),
                    ustreamer_flags: Some(UstreamerFlags {
                        send_video_playback_config: Some(true),
                        ..Default::default()
                    }),
                    unencrypted_onesie_innertube_request: Some(vec![0x07]),
                    use_jsonformatter_to_parse_player_response: Some(false),
                    ..Default::default()
                }),
                onesie_ustreamer_config: Some(vec![0x08]),
                max_vp9_height: Some(1080),
                client_display_height: Some(1920),
                streamer_context: Some(StreamerContext {
                    po_token: Some(vec![0x09]),
                    ..Default::default()
                }),
                request_target: Some(
                    OnesieRequestTarget::OnesieRequestTargetEncryptedPlayerService,
                ),
                buffered_ranges: vec![BufferedRange {
                    format_id: Some(FormatId {
                        itag: Some(137),
                        ..Default::default()
                    }),
                    start_time_ms: Some(0),
                    duration_ms: Some(1),
                    start_segment_index: Some(0),
                    end_segment_index: Some(0),
                    ..Default::default()
                }],
                reload_playback_params: Some(ReloadPlaybackParams {
                    token: Some("rt".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            OnesieRequest::encode,
            OnesieRequest::decode,
        );
        assert_round_trip(
            OnesieInnertubeRequest {
                url: Some("https://www.youtube.com/youtubei/v1/player".to_string()),
                headers: vec![HttpHeader {
                    name: Some("X-Test".to_string()),
                    value: Some("1".to_string()),
                    ..Default::default()
                }],
                body: Some("{}".to_string()),
                proxied_by_trusted_bandaid: Some(true),
                skip_response_encryption: Some(false),
                ..Default::default()
            },
            OnesieInnertubeRequest::encode,
            OnesieInnertubeRequest::decode,
        );
        assert_round_trip(
            OnesieHeader {
                r#type: Some(OnesieHeaderType::Media),
                video_id: Some("v".to_string()),
                itag: Some("137".to_string()),
                crypto_params: Some(CryptoParams {
                    hmac: Some(vec![0x01]),
                    iv: Some(vec![0x02]),
                    compression_type: Some(CryptoParamsCompressionType::Val1),
                    ..Default::default()
                }),
                last_modified: Some(4242),
                expected_media_size_bytes: Some(100_000),
                restricted_formats: vec!["140".to_string()],
                xtags: Some("x".to_string()),
                sequence_number: Some(3),
                field23: Some(UnknownMessage1 {
                    video_id: Some("v2".to_string()),
                    ..Default::default()
                }),
                field34: Some(UnknownMessage2 {
                    itag_denylist: vec!["999".to_string()],
                    ..Default::default()
                }),
                ..Default::default()
            },
            OnesieHeader::encode,
            OnesieHeader::decode,
        );
        assert_round_trip(
            OnesieInnertubeResponse {
                onesie_proxy_status: Some(OnesieProxyStatus::Ok),
                http_status: Some(200),
                headers: vec![HttpHeader {
                    name: Some("Content-Type".to_string()),
                    value: Some("application/x-protobuf".to_string()),
                    ..Default::default()
                }],
                body: Some(vec![0x0A, 0x0B]),
                ..Default::default()
            },
            OnesieInnertubeResponse::encode,
            OnesieInnertubeResponse::decode,
        );
        assert_round_trip(
            UstreamerFlags {
                send_video_playback_config: Some(false),
                ..Default::default()
            },
            UstreamerFlags::encode,
            UstreamerFlags::decode,
        );
    }

    #[test]
    fn ustreamer_flags_fixture() {
        // Inventory: only 2 send_video_playback_config BOOL. Tag = 2<<3 = 0x10; 1.
        let fixture: Vec<u8> = vec![0x10, 0x01];
        check(
            &fixture,
            UstreamerFlags {
                send_video_playback_config: Some(true),
                ..Default::default()
            },
            UstreamerFlags::decode,
            UstreamerFlags::encode,
        );
    }

    #[test]
    fn innertube_request_fixture() {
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
        let fixture: Vec<u8> = vec![
            0x0A, 0x01, 0x01, 0x12, 0x02, 0x02, 0x03, 0x2A, 0x01, 0x04, 0x32, 0x01, 0x05, 0x3A,
            0x01, 0x06, 0x4A, 0x03, 0x72, 0x70, 0x63, 0x50, 0x01, 0x68, 0x00, 0x70, 0x01, 0x7A,
            0x02, 0x10, 0x01, 0x82, 0x01, 0x01, 0x07, 0x88, 0x01, 0x00,
        ];
        check(
            &fixture,
            InnertubeRequest {
                context: Some(vec![0x01]),
                encrypted_onesie_innertube_request: Some(vec![0x02, 0x03]),
                encrypted_client_key: Some(vec![0x04]),
                iv: Some(vec![0x05]),
                hmac: Some(vec![0x06]),
                reverse_proxy_config: Some("rpc".to_string()),
                serialize_response_as_json: Some(true),
                enable_ad_placements_preroll: Some(false),
                enable_compression: Some(true),
                ustreamer_flags: Some(UstreamerFlags {
                    send_video_playback_config: Some(true),
                    ..Default::default()
                }),
                unencrypted_onesie_innertube_request: Some(vec![0x07]),
                use_jsonformatter_to_parse_player_response: Some(false),
                ..Default::default()
            },
            InnertubeRequest::decode,
            InnertubeRequest::encode,
        );
    }

    #[test]
    fn onesie_innertube_request_fixture() {
        // Inventory: 1 url STRING; 2 headers List<HttpHeader>; 3 body STRING;
        // 4 proxied_by_trusted_bandaid BOOL; 6 skip_response_encryption BOOL (tag 0x30).
        // f2 len 6: HttpHeader{"X","1"} = 0A 01 58 12 01 31. body "{}" = 7B 7D.
        let fixture: Vec<u8> = vec![
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x75, 0x12, 0x06, 0x0A,
            0x01, 0x58, 0x12, 0x01, 0x31, 0x1A, 0x02, 0x7B, 0x7D, 0x20, 0x01, 0x30, 0x00,
        ];
        check(
            &fixture,
            OnesieInnertubeRequest {
                url: Some("https://u".to_string()),
                headers: vec![HttpHeader {
                    name: Some("X".to_string()),
                    value: Some("1".to_string()),
                    ..Default::default()
                }],
                body: Some("{}".to_string()),
                proxied_by_trusted_bandaid: Some(true),
                skip_response_encryption: Some(false),
                ..Default::default()
            },
            OnesieInnertubeRequest::decode,
            OnesieInnertubeRequest::encode,
        );
    }

    #[test]
    fn crypto_params_fixture() {
        // Inventory: 4 hmac BYTES, 5 iv BYTES, 6 compression_type enum. (No fields 1-3.)
        // f4 tag = 4<<3|2 = 0x22; f5 tag 0x2A; f6 tag 0x30, VAL_2 = 2.
        let fixture: Vec<u8> = vec![0x22, 0x01, 0xAA, 0x2A, 0x02, 0xBB, 0xCC, 0x30, 0x02];
        check(
            &fixture,
            CryptoParams {
                hmac: Some(vec![0xAA]),
                iv: Some(vec![0xBB, 0xCC]),
                compression_type: Some(CryptoParamsCompressionType::Val2),
                ..Default::default()
            },
            CryptoParams::decode,
            CryptoParams::encode,
        );
    }

    #[test]
    fn onesie_header_fixture() {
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
        let fixture: Vec<u8> = vec![
            0x08, 0x01, 0x12, 0x01, 0x76, 0x1A, 0x03, 0x31, 0x33, 0x37, 0x22, 0x08, 0x22, 0x01,
            0x01, 0x2A, 0x01, 0x02, 0x30, 0x01, 0x28, 0x92, 0x21, 0x38, 0xA0, 0x8D, 0x06, 0x5A,
            0x03, 0x31, 0x34, 0x30, 0x7A, 0x01, 0x78, 0x90, 0x01, 0x03, 0xBA, 0x01, 0x04, 0x12,
            0x02, 0x76, 0x32, 0x92, 0x02, 0x05, 0x0A, 0x03, 0x39, 0x39, 0x39,
        ];
        check(
            &fixture,
            OnesieHeader {
                r#type: Some(OnesieHeaderType::Media),
                video_id: Some("v".to_string()),
                itag: Some("137".to_string()),
                crypto_params: Some(CryptoParams {
                    hmac: Some(vec![0x01]),
                    iv: Some(vec![0x02]),
                    compression_type: Some(CryptoParamsCompressionType::Val1),
                    ..Default::default()
                }),
                last_modified: Some(4242),
                expected_media_size_bytes: Some(100000),
                restricted_formats: vec!["140".to_string()],
                xtags: Some("x".to_string()),
                sequence_number: Some(3),
                field23: Some(UnknownMessage1 {
                    video_id: Some("v2".to_string()),
                    ..Default::default()
                }),
                field34: Some(UnknownMessage2 {
                    itag_denylist: vec!["999".to_string()],
                    ..Default::default()
                }),
                ..Default::default()
            },
            OnesieHeader::decode,
            OnesieHeader::encode,
        );
    }

    #[test]
    fn onesie_header_unknown_message1_fixture() {
        // Inventory (OnesieHeader.UnknownMessage1): only 2 video_id STRING. Tag 0x12.
        let fixture: Vec<u8> = vec![0x12, 0x02, 0x76, 0x32];
        check(
            &fixture,
            UnknownMessage1 {
                video_id: Some("v2".to_string()),
                ..Default::default()
            },
            UnknownMessage1::decode,
            UnknownMessage1::encode,
        );
    }

    #[test]
    fn onesie_header_unknown_message2_fixture() {
        // Inventory (OnesieHeader.UnknownMessage2): 1 itag_denylist List<String> repeated.
        let fixture: Vec<u8> = vec![0x0A, 0x03, 0x39, 0x39, 0x39, 0x0A, 0x03, 0x39, 0x39, 0x38];
        check(
            &fixture,
            UnknownMessage2 {
                itag_denylist: vec!["999".to_string(), "998".to_string()],
                ..Default::default()
            },
            UnknownMessage2::decode,
            UnknownMessage2::encode,
        );
    }

    #[test]
    fn onesie_innertube_response_fixture() {
        // Inventory: 1 onesie_proxy_status OnesieProxyStatus; 2 http_status INT32;
        // 3 headers List<HttpHeader>; 4 body BYTES.
        // OK=1. 200 -> C8 01. f3 len 9: HttpHeader{"X-R","ok"} = 0A 03 58 2D 52 12 02 6F 6B.
        let fixture: Vec<u8> = vec![
            0x08, 0x01, 0x10, 0xC8, 0x01, 0x1A, 0x09, 0x0A, 0x03, 0x58, 0x2D, 0x52, 0x12, 0x02,
            0x6F, 0x6B, 0x22, 0x01, 0x0A,
        ];
        check(
            &fixture,
            OnesieInnertubeResponse {
                onesie_proxy_status: Some(OnesieProxyStatus::Ok),
                http_status: Some(200),
                headers: vec![HttpHeader {
                    name: Some("X-R".to_string()),
                    value: Some("ok".to_string()),
                    ..Default::default()
                }],
                body: Some(vec![0x0A]),
                ..Default::default()
            },
            OnesieInnertubeResponse::decode,
            OnesieInnertubeResponse::encode,
        );
    }

    #[test]
    fn onesie_request_fixture() {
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
        let fixture: Vec<u8> = vec![
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x61, 0x0A, 0x09, 0x68,
            0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x62, 0x12, 0x04, 0xA8, 0x01, 0xE8, 0x02,
            0x1A, 0x03, 0x0A, 0x01, 0x01, 0x22, 0x01, 0x08, 0x28, 0xB8, 0x08, 0x30, 0x80, 0x0F,
            0x52, 0x03, 0x12, 0x01, 0x09, 0x68, 0x01, 0x72, 0x0C, 0x0A, 0x02, 0x08, 0x12, 0x10,
            0x00, 0x18, 0x01, 0x20, 0x00, 0x28, 0x00, 0x7A, 0x04, 0x0A, 0x02, 0x72, 0x74,
        ];
        check(
            &fixture,
            OnesieRequest {
                urls: vec!["https://a".to_string(), "https://b".to_string()],
                client_abr_state: Some(ClientAbrState {
                    sticky_resolution: Some(360),
                    ..Default::default()
                }),
                innertube_request: Some(InnertubeRequest {
                    context: Some(vec![0x01]),
                    ..Default::default()
                }),
                onesie_ustreamer_config: Some(vec![0x08]),
                max_vp9_height: Some(1080),
                client_display_height: Some(1920),
                streamer_context: Some(StreamerContext {
                    po_token: Some(vec![0x09]),
                    ..Default::default()
                }),
                request_target: Some(
                    OnesieRequestTarget::OnesieRequestTargetEncryptedPlayerService,
                ),
                buffered_ranges: vec![BufferedRange {
                    format_id: Some(FormatId {
                        itag: Some(18),
                        ..Default::default()
                    }),
                    start_time_ms: Some(0),
                    duration_ms: Some(1),
                    start_segment_index: Some(0),
                    end_segment_index: Some(0),
                    ..Default::default()
                }],
                reload_playback_params: Some(ReloadPlaybackParams {
                    token: Some("rt".to_string()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            OnesieRequest::decode,
            OnesieRequest::encode,
        );
    }
}
