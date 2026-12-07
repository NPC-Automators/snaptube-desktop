//! Hand-written Square Wire codecs for the SABR "common" proto messages
//! (Wave R6, ported from the Kotlin Wave K4a codecs in SabrMessagesCommon.kt).
//!
//! Rules that apply to every message in this module:
//! - PROTO_2 semantics: every singular field is an `Option` so presence is
//!   preserved; encode omits `None` fields. Repeated fields default to an
//!   empty `Vec`.
//! - Unknown fields are preserved verbatim in `unknown_fields` (raw tag +
//!   value bytes) and appended on encode, mirroring Square Wire, so a
//!   decode -> encode round trip is byte-exact for data this codec does
//!   not model.
//! - Unknown ENUM values decode to `None` but are PRESERVED via
//!   `unknown_fields` (documented divergence; see enums).
//! - Repeated numeric fields are encoded unpacked and decoded from BOTH
//!   unpacked and packed forms.
//! - Fields are encoded in ascending tag order, as the Square Wire
//!   adapters do.

use super::codec::{WireReader, WireResult, WireWriter};

/// misc/common.proto: 1 itag INT32, 2 last_modified UINT64, 3 xtags STRING.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FormatId {
    pub itag: Option<i32>,
    pub last_modified: Option<i64>,
    pub xtags: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl FormatId {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.itag {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.last_modified {
            w.write_tag(2, 0);
            w.write_uint64(v);
        }
        if let Some(v) = &self.xtags {
            w.write_tag(3, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut itag: Option<i32> = None;
        let mut last_modified: Option<i64> = None;
        let mut xtags: Option<String> = None;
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
                        itag = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        last_modified = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        xtags = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            itag,
            last_modified,
            xtags,
            unknown_fields,
        })
    }
}

/// misc/common.proto: all INT32.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Range {
    pub legacy_start: Option<i32>,
    pub legacy_end: Option<i32>,
    pub start: Option<i32>,
    pub end: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl Range {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.legacy_start {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.legacy_end {
            w.write_tag(2, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.start {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.end {
            w.write_tag(4, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut legacy_start: Option<i32> = None;
        let mut legacy_end: Option<i32> = None;
        let mut start: Option<i32> = None;
        let mut end: Option<i32> = None;
        while !reader.exhausted() {
            let field_start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        legacy_start = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        legacy_end = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        start = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        end = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                }
            }
        }
        Ok(Self {
            legacy_start,
            legacy_end,
            start,
            end,
            unknown_fields,
        })
    }
}

/// video_streaming/time_range.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TimeRange {
    pub start: Option<i64>,
    pub duration: Option<i64>,
    pub timescale: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl TimeRange {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.start {
            w.write_tag(1, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.duration {
            w.write_tag(2, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.timescale {
            w.write_tag(3, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut start: Option<i64> = None;
        let mut duration: Option<i64> = None;
        let mut timescale: Option<i32> = None;
        while !reader.exhausted() {
            let field_start = reader.pos;
            let raw_tag = reader.read_tag()?;
            if raw_tag == -1 {
                break;
            }
            let wt = raw_tag & 7;
            match raw_tag >> 3 {
                1 => {
                    if wt == 0 {
                        start = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        duration = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        timescale = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[field_start..reader.pos]);
                }
            }
        }
        Ok(Self {
            start,
            duration,
            timescale,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HttpHeader {
    pub name: Option<String>,
    pub value: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl HttpHeader {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.name {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.value {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut name: Option<String> = None;
        let mut value: Option<String> = None;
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
                        name = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        value = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            name,
            value,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyValuePair {
    pub key: Option<String>,
    pub value: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl KeyValuePair {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.key {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.value {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut key: Option<String> = None;
        let mut value: Option<String> = None;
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
                        key = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        value = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            key,
            value,
            unknown_fields,
        })
    }
}

/// dywx/media_data.proto: 1 key STRING (required in the original), 2 value STRING, 3 binaryValue BYTES.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct KeyValue {
    pub key: Option<String>,
    pub value: Option<String>,
    pub binary_value: Option<Vec<u8>>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl KeyValue {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.key {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.value {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.binary_value {
            w.write_tag(3, 2);
            w.write_bytes(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut key: Option<String> = None;
        let mut value: Option<String> = None;
        let mut binary_value: Option<Vec<u8>> = None;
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
                        key = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        value = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        binary_value = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            key,
            value,
            binary_value,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IdentifierToken {
    pub request_number: Option<i32>,
    pub field5: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl IdentifierToken {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.request_number {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.field5 {
            w.write_tag(5, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut request_number: Option<i32> = None;
        let mut field5: Option<i32> = None;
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
                        request_number = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        field5 = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            request_number,
            field5,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PlaybackAuthorization {
    pub authorized_formats: Vec<AuthorizedFormat>,
    pub sabr_license_constraint: Option<Vec<u8>>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl PlaybackAuthorization {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.authorized_formats {
            w.write_tag(1, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = &self.sabr_license_constraint {
            w.write_tag(2, 2);
            w.write_bytes(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut authorized_formats: Vec<AuthorizedFormat> = Vec::new();
        let mut sabr_license_constraint: Option<Vec<u8>> = None;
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
                        authorized_formats.push(AuthorizedFormat::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        sabr_license_constraint = Some(reader.read_bytes()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            authorized_formats,
            sabr_license_constraint,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AuthorizedFormat {
    pub track_type: Option<i32>,
    pub is_hdr: Option<bool>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl AuthorizedFormat {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.track_type {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = self.is_hdr {
            w.write_tag(2, 0);
            w.write_bool(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut track_type: Option<i32> = None;
        let mut is_hdr: Option<bool> = None;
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
                        track_type = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        is_hdr = Some(reader.read_varint()? != 0);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            track_type,
            is_hdr,
            unknown_fields,
        })
    }
}

/// misc/common.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SnackbarMessage {
    pub content: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl SnackbarMessage {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.content {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut content: Option<i32> = None;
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
                        content = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                _ => {
                    reader.skip(wt)?;
                    unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                }
            }
        }
        Ok(Self {
            content,
            unknown_fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check_round_trip<T: PartialEq + std::fmt::Debug>(
        message: &T,
        encode: fn(&T) -> Vec<u8>,
        decode: fn(&[u8]) -> WireResult<T>,
    ) {
        let encoded = encode(message);
        let decoded = decode(&encoded).unwrap();
        assert_eq!(message, &decoded);
        assert_eq!(encoded, encode(&decoded));
    }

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

    // From SabrWireCodecTests.formatIdFixture.
    #[test]
    fn format_id_fixture() {
        // field 1 (itag, varint): tag 0x08; 137 = 0x89 0x01 (137 = 9 + 1*128).
        // field 2 (last_modified, varint): tag 0x10; 123456789 =
        //   21 + 26*128 + 111*16384 + 58*2097152 -> 0x95 0x9A 0xEF 0x3A.
        // field 3 (xtags, string): tag 0x1A, len 2, "xt" = 0x78 0x74.
        let fixture: Vec<u8> = vec![
            0x08, 0x89, 0x01, 0x10, 0x95, 0x9A, 0xEF, 0x3A, 0x1A, 0x02, 0x78, 0x74,
        ];
        let expected = FormatId {
            itag: Some(137),
            last_modified: Some(123456789),
            xtags: Some("xt".to_string()),
            ..Default::default()
        };
        let decoded = FormatId::decode(&fixture).unwrap();
        assert_eq!(expected, decoded);
        assert_eq!(fixture, decoded.encode());
    }

    // From SabrWireCodecTests.commonMessagesRoundTrip (this file's messages).
    #[test]
    fn common_messages_round_trip() {
        check_round_trip(
            &Range {
                legacy_start: Some(1),
                legacy_end: Some(2),
                start: Some(3),
                end: Some(4),
                ..Default::default()
            },
            |m| m.encode(),
            |b| Range::decode(b),
        );
        check_round_trip(
            &TimeRange {
                start: Some(1000),
                duration: Some(2000),
                timescale: Some(90000),
                ..Default::default()
            },
            |m| m.encode(),
            |b| TimeRange::decode(b),
        );
        check_round_trip(
            &HttpHeader {
                name: Some("Accept".to_string()),
                value: Some("application/vnd.yt-ump".to_string()),
                ..Default::default()
            },
            |m| m.encode(),
            |b| HttpHeader::decode(b),
        );
        check_round_trip(
            &KeyValuePair {
                key: Some("k".to_string()),
                value: Some("v".to_string()),
                ..Default::default()
            },
            |m| m.encode(),
            |b| KeyValuePair::decode(b),
        );
        check_round_trip(
            &KeyValue {
                key: Some("k".to_string()),
                value: Some("v".to_string()),
                binary_value: Some(vec![0x01, 0xFE]),
                ..Default::default()
            },
            |m| m.encode(),
            |b| KeyValue::decode(b),
        );
        check_round_trip(
            &IdentifierToken {
                request_number: Some(7),
                field5: Some(9),
                ..Default::default()
            },
            |m| m.encode(),
            |b| IdentifierToken::decode(b),
        );
        check_round_trip(
            &SnackbarMessage {
                content: Some(3),
                ..Default::default()
            },
            |m| m.encode(),
            |b| SnackbarMessage::decode(b),
        );
        check_round_trip(
            &PlaybackAuthorization {
                authorized_formats: vec![AuthorizedFormat {
                    track_type: Some(1),
                    is_hdr: Some(true),
                    ..Default::default()
                }],
                sabr_license_constraint: Some(vec![0x0A, 0x0B]),
                ..Default::default()
            },
            |m| m.encode(),
            |b| PlaybackAuthorization::decode(b),
        );
    }

    // From SabrWireCodecTests.emptyMessagesRoundTrip (this file's message).
    #[test]
    fn empty_messages_round_trip() {
        // An all-default message encodes to zero bytes and decodes back equal.
        assert_eq!(Vec::<u8>::new(), FormatId::default().encode());
        assert_eq!(FormatId::default(), FormatId::decode(&[]).unwrap());
    }

    // From SabrWireInventoryFixtureTests.rangeFixture.
    #[test]
    fn range_fixture() {
        // Inventory: Range = 1 legacy_start, 2 legacy_end, 3 start, 4 end, all INT32.
        // f1 tag 0x08; -1 as sign-extended INT32 varint = 10 bytes FF*9 01.
        // f2 tag 0x10; 300 = 44 + 2*128 -> AC 02. f3 tag 0x18; 5. f4 tag 0x20; 99 = 0x63.
        let fixture: Vec<u8> = vec![
            0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01, 0x10, 0xAC, 0x02,
            0x18, 0x05, 0x20, 0x63,
        ];
        check_fixture(
            &fixture,
            &Range {
                legacy_start: Some(-1),
                legacy_end: Some(300),
                start: Some(5),
                end: Some(99),
                ..Default::default()
            },
            |b| Range::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.timeRangeFixture.
    #[test]
    fn time_range_fixture() {
        // Inventory: 1 start INT64, 2 duration INT64, 3 timescale INT32.
        // 90000 = 16 + 63*128 + 5*16384 -> 90 BF 05. 45000 = 72 + 95*128 + 2*16384 -> C8 DF 02.
        // timescale tag = 3<<3 = 0x18; 1000 = 104 + 7*128 -> E8 07.
        let fixture: Vec<u8> = vec![
            0x08, 0x90, 0xBF, 0x05, 0x10, 0xC8, 0xDF, 0x02, 0x18, 0xE8, 0x07,
        ];
        check_fixture(
            &fixture,
            &TimeRange {
                start: Some(90000),
                duration: Some(45000),
                timescale: Some(1000),
                ..Default::default()
            },
            |b| TimeRange::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.httpHeaderFixture.
    #[test]
    fn http_header_fixture() {
        // Inventory: 1 name STRING (tag 0x0A), 2 value STRING (tag 0x12).
        // "X-H" = 58 2D 48, "val" = 76 61 6C.
        let fixture: Vec<u8> = vec![0x0A, 0x03, 0x58, 0x2D, 0x48, 0x12, 0x03, 0x76, 0x61, 0x6C];
        check_fixture(
            &fixture,
            &HttpHeader {
                name: Some("X-H".to_string()),
                value: Some("val".to_string()),
                ..Default::default()
            },
            |b| HttpHeader::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.keyValuePairFixture.
    #[test]
    fn key_value_pair_fixture() {
        // Inventory: 1 key STRING, 2 value STRING. "k1" = 6B 31, "v1" = 76 31.
        let fixture: Vec<u8> = vec![0x0A, 0x02, 0x6B, 0x31, 0x12, 0x02, 0x76, 0x31];
        check_fixture(
            &fixture,
            &KeyValuePair {
                key: Some("k1".to_string()),
                value: Some("v1".to_string()),
                ..Default::default()
            },
            |b| KeyValuePair::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.keyValueFixture.
    #[test]
    fn key_value_fixture() {
        // Inventory (dywx/media_data.proto): 1 key STRING, 2 value STRING, 3 binaryValue BYTES.
        // f3 tag = 3<<3|2 = 0x1A, len 2, raw DE AD.
        let fixture: Vec<u8> = vec![0x0A, 0x01, 0x6B, 0x12, 0x01, 0x76, 0x1A, 0x02, 0xDE, 0xAD];
        check_fixture(
            &fixture,
            &KeyValue {
                key: Some("k".to_string()),
                value: Some("v".to_string()),
                binary_value: Some(vec![0xDE, 0xAD]),
                ..Default::default()
            },
            |b| KeyValue::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.identifierTokenFixture.
    #[test]
    fn identifier_token_fixture() {
        // Inventory: 1 request_number INT32, 5 field5 INT32 (note the tag gap: no fields 2-4).
        // f1 tag 0x08; 300 -> AC 02. f5 tag = 5<<3 = 0x28; 7.
        let fixture: Vec<u8> = vec![0x08, 0xAC, 0x02, 0x28, 0x07];
        check_fixture(
            &fixture,
            &IdentifierToken {
                request_number: Some(300),
                field5: Some(7),
                ..Default::default()
            },
            |b| IdentifierToken::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.authorizedFormatFixture.
    #[test]
    fn authorized_format_fixture() {
        // Inventory: 1 track_type INT32, 2 is_hdr BOOL. is_hdr=false is PRESENT
        // (PROTO_2), so it still encodes as tag 0x10 + 0x00.
        let fixture: Vec<u8> = vec![0x08, 0x02, 0x10, 0x00];
        check_fixture(
            &fixture,
            &AuthorizedFormat {
                track_type: Some(2),
                is_hdr: Some(false),
                ..Default::default()
            },
            |b| AuthorizedFormat::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.playbackAuthorizationFixture.
    #[test]
    fn playback_authorization_fixture() {
        // Inventory: 1 authorized_formats List<AuthorizedFormat> repeated,
        // 2 sabr_license_constraint BYTES.
        // f1 tag 0x0A, len 4: AuthorizedFormat{1: 1 -> 08 01; 2: true -> 10 01}.
        // f2 tag 0x12, len 1, 0x0A.
        let fixture: Vec<u8> = vec![0x0A, 0x04, 0x08, 0x01, 0x10, 0x01, 0x12, 0x01, 0x0A];
        check_fixture(
            &fixture,
            &PlaybackAuthorization {
                authorized_formats: vec![AuthorizedFormat {
                    track_type: Some(1),
                    is_hdr: Some(true),
                    ..Default::default()
                }],
                sabr_license_constraint: Some(vec![0x0A]),
                ..Default::default()
            },
            |b| PlaybackAuthorization::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.snackbarMessageFixture.
    #[test]
    fn snackbar_message_fixture() {
        // Inventory: 1 content INT32. tag 0x08; 17 = 0x11.
        let fixture: Vec<u8> = vec![0x08, 0x11];
        check_fixture(
            &fixture,
            &SnackbarMessage {
                content: Some(17),
                ..Default::default()
            },
            |b| SnackbarMessage::decode(b),
            |m| m.encode(),
        );
    }
}
