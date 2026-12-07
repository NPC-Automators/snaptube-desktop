//! Hand-written Square Wire codecs for the SABR "data" proto messages
//! (dywx/media_data.proto; Wave R6, ported from the Kotlin Wave K4a codecs
//! in SabrMessagesData.kt). The same rules as in messages_common apply:
//! PROTO_2 presence via `Option`, unknown fields preserved verbatim in
//! `unknown_fields` and appended on encode, unknown enum values preserved
//! via `unknown_fields`, repeated numeric fields encoded unpacked and
//! decoded from both unpacked and packed forms, ascending tag order.

use super::codec::{WireReader, WireResult, WireWriter};
use super::enums::{SabrEnum, StreamType};
use super::messages_common::KeyValue;

/// dywx/media_data.proto - NOT wire-sent to a server; this is the plugin DataSource open-parameters message. selectStreamTypes is a repeated enum: encoded unpacked, decoded from both packed and unpacked forms; unknown enum values in the list are preserved via unknownFields (see the unknown-enum rule in SabrEnums.kt).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataParams {
    pub url: Option<String>,
    pub start_position: Option<i64>,
    pub end_position: Option<i64>,
    pub start_time_ms: Option<i64>,
    pub length: Option<i64>,
    pub timeout_ms: Option<i32>,
    pub select_stream_types: Vec<StreamType>,
    pub headers: Vec<KeyValue>,
    pub options: Vec<KeyValue>,
    pub request_method: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl DataParams {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.url {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = self.start_position {
            w.write_tag(2, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.end_position {
            w.write_tag(3, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.start_time_ms {
            w.write_tag(4, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.length {
            w.write_tag(5, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.timeout_ms {
            w.write_tag(6, 0);
            w.write_int32(v);
        }
        for e in &self.select_stream_types {
            w.write_tag(7, 0);
            w.write_enum(*e);
        }
        for e in &self.headers {
            w.write_tag(8, 2);
            w.write_message(&e.encode());
        }
        for e in &self.options {
            w.write_tag(9, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = &self.request_method {
            w.write_tag(10, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut url: Option<String> = None;
        let mut start_position: Option<i64> = None;
        let mut end_position: Option<i64> = None;
        let mut start_time_ms: Option<i64> = None;
        let mut length: Option<i64> = None;
        let mut timeout_ms: Option<i32> = None;
        let mut select_stream_types: Vec<StreamType> = Vec::new();
        let mut headers: Vec<KeyValue> = Vec::new();
        let mut options: Vec<KeyValue> = Vec::new();
        let mut request_method: Option<String> = None;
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
                        url = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        start_position = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        end_position = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        start_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        length = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        timeout_ms = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                7 => match wt {
                    // K7-A2: unknown enum values are preserved into
                    // unknownFields (as an unpacked element), exactly
                    // like Square Wire, instead of being dropped.
                    0 => {
                        let v = reader.read_varint()? as i32;
                        match StreamType::from_value(v) {
                            Some(e) => select_stream_types.push(e),
                            None => {
                                unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                            }
                        }
                    }
                    2 => {
                        let sub_bytes = reader.read_bytes()?;
                        let mut sub = WireReader::new(&sub_bytes);
                        while !sub.exhausted() {
                            let v = sub.read_varint()? as i32;
                            match StreamType::from_value(v) {
                                Some(e) => select_stream_types.push(e),
                                None => {
                                    let mut w2 = WireWriter::new();
                                    w2.write_tag(7, 0);
                                    w2.write_varint(v as u64);
                                    unknown_fields.extend_from_slice(&w2.into_bytes());
                                }
                            }
                        }
                    }
                    _ => {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                },
                8 => {
                    if wt == 2 {
                        headers.push(KeyValue::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                9 => {
                    if wt == 2 {
                        options.push(KeyValue::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                10 => {
                    if wt == 2 {
                        request_method = Some(reader.read_string()?);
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
            url,
            start_position,
            end_position,
            start_time_ms,
            length,
            timeout_ms,
            select_stream_types,
            headers,
            options,
            request_method,
            unknown_fields,
        })
    }
}

/// dywx/media_data.proto.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MediaPacket {
    pub stream_type: Option<StreamType>,
    pub start_time_ms: Option<i64>,
    pub duration_ms: Option<i64>,
    pub total_durations: Option<i64>,
    pub offset: Option<i64>,
    pub sequence_number: Option<i32>,
    pub data: Option<Vec<u8>>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl MediaPacket {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.stream_type {
            w.write_tag(1, 0);
            w.write_enum(v);
        }
        if let Some(v) = self.start_time_ms {
            w.write_tag(2, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.duration_ms {
            w.write_tag(4, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.total_durations {
            w.write_tag(5, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.offset {
            w.write_tag(6, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.sequence_number {
            w.write_tag(7, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.data {
            w.write_tag(8, 2);
            w.write_bytes(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut stream_type: Option<StreamType> = None;
        let mut start_time_ms: Option<i64> = None;
        let mut duration_ms: Option<i64> = None;
        let mut total_durations: Option<i64> = None;
        let mut offset: Option<i64> = None;
        let mut sequence_number: Option<i32> = None;
        let mut data: Option<Vec<u8>> = None;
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
                        let v = reader.read_varint()? as i32;
                        match StreamType::from_value(v) {
                            Some(e) => stream_type = Some(e),
                            None => {
                                unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                            }
                        }
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        start_time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 0 {
                        duration_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        total_durations = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                6 => {
                    if wt == 0 {
                        offset = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                7 => {
                    if wt == 0 {
                        sequence_number = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                8 => {
                    if wt == 2 {
                        data = Some(reader.read_bytes()?);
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
            stream_type,
            start_time_ms,
            duration_ms,
            total_durations,
            offset,
            sequence_number,
            data,
            unknown_fields,
        })
    }
}

/// dywx/media_data.proto - return value of the SABR DataSource open call.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataSourceInfo {
    pub stream_infos: Vec<StreamInfo>,
    pub content_length: Option<i64>,
    pub time_ms: Option<i64>,
    pub metadata: Vec<KeyValue>,
    pub status_code: Option<i32>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl DataSourceInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        for e in &self.stream_infos {
            w.write_tag(1, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = self.content_length {
            w.write_tag(2, 0);
            w.write_int64(v);
        }
        if let Some(v) = self.time_ms {
            w.write_tag(3, 0);
            w.write_int64(v);
        }
        for e in &self.metadata {
            w.write_tag(4, 2);
            w.write_message(&e.encode());
        }
        if let Some(v) = self.status_code {
            w.write_tag(5, 0);
            w.write_int32(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut stream_infos: Vec<StreamInfo> = Vec::new();
        let mut content_length: Option<i64> = None;
        let mut time_ms: Option<i64> = None;
        let mut metadata: Vec<KeyValue> = Vec::new();
        let mut status_code: Option<i32> = None;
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
                        stream_infos.push(StreamInfo::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        content_length = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 0 {
                        time_ms = Some(reader.read_varint()? as i64);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        metadata.push(KeyValue::decode(&reader.read_bytes()?)?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 0 {
                        status_code = Some(reader.read_varint()? as i32);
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
            stream_infos,
            content_length,
            time_ms,
            metadata,
            status_code,
            unknown_fields,
        })
    }
}

/// dywx/media_data.proto. mineType is spelled as generated in the original [sic]. streamId/streamType are REQUIRED in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StreamInfo {
    pub stream_id: Option<String>,
    pub stream_type: Option<StreamType>,
    pub mine_type: Option<String>,
    pub quality: Option<String>,
    pub language: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl StreamInfo {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = &self.stream_id {
            w.write_tag(1, 2);
            w.write_string(v);
        }
        if let Some(v) = self.stream_type {
            w.write_tag(2, 0);
            w.write_enum(v);
        }
        if let Some(v) = &self.mine_type {
            w.write_tag(3, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.quality {
            w.write_tag(4, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.language {
            w.write_tag(5, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut stream_id: Option<String> = None;
        let mut stream_type: Option<StreamType> = None;
        let mut mine_type: Option<String> = None;
        let mut quality: Option<String> = None;
        let mut language: Option<String> = None;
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
                        stream_id = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 0 {
                        let v = reader.read_varint()? as i32;
                        match StreamType::from_value(v) {
                            Some(e) => stream_type = Some(e),
                            None => {
                                unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                            }
                        }
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        mine_type = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                4 => {
                    if wt == 2 {
                        quality = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                5 => {
                    if wt == 2 {
                        language = Some(reader.read_string()?);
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
            stream_id,
            stream_type,
            mine_type,
            quality,
            language,
            unknown_fields,
        })
    }
}

/// dywx/media_data.proto. code is REQUIRED in the original.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DataError {
    pub code: Option<i32>,
    pub message: Option<String>,
    pub details: Option<String>,
    /// Raw bytes of fields this codec does not know, preserved verbatim (tag + value) and appended on encode, mirroring Square Wire's unknownFields.
    pub unknown_fields: Vec<u8>,
}

impl DataError {
    pub fn encode(&self) -> Vec<u8> {
        let mut w = WireWriter::new();
        if let Some(v) = self.code {
            w.write_tag(1, 0);
            w.write_int32(v);
        }
        if let Some(v) = &self.message {
            w.write_tag(2, 2);
            w.write_string(v);
        }
        if let Some(v) = &self.details {
            w.write_tag(3, 2);
            w.write_string(v);
        }
        w.write_raw(&self.unknown_fields);
        w.into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> WireResult<Self> {
        let mut reader = WireReader::new(bytes);
        let mut unknown_fields: Vec<u8> = Vec::new();
        let mut code: Option<i32> = None;
        let mut message: Option<String> = None;
        let mut details: Option<String> = None;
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
                        code = Some(reader.read_varint()? as i32);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                2 => {
                    if wt == 2 {
                        message = Some(reader.read_string()?);
                    } else {
                        reader.skip(wt)?;
                        unknown_fields.extend_from_slice(&bytes[start..reader.pos]);
                    }
                }
                3 => {
                    if wt == 2 {
                        details = Some(reader.read_string()?);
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
            code,
            message,
            details,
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

    // From SabrWireCodecTests.dataMessagesRoundTrip.
    #[test]
    fn data_messages_round_trip() {
        check_round_trip(
            &DataParams {
                url: Some("https://example.com/sabr".to_string()),
                start_position: Some(10),
                end_position: Some(20),
                start_time_ms: Some(30),
                length: Some(40),
                timeout_ms: Some(5000),
                select_stream_types: vec![StreamType::Video, StreamType::Audio],
                headers: vec![KeyValue {
                    key: Some("h".to_string()),
                    value: Some("1".to_string()),
                    ..Default::default()
                }],
                options: vec![KeyValue {
                    key: Some("o".to_string()),
                    binary_value: Some(vec![0x03]),
                    ..Default::default()
                }],
                request_method: Some("POST".to_string()),
                ..Default::default()
            },
            |m| m.encode(),
            |b| DataParams::decode(b),
        );
        check_round_trip(
            &MediaPacket {
                stream_type: Some(StreamType::Video),
                start_time_ms: Some(100),
                duration_ms: Some(200),
                total_durations: Some(300),
                offset: Some(400),
                sequence_number: Some(5),
                data: Some(vec![0x01, 0x02, 0x03]),
                ..Default::default()
            },
            |m| m.encode(),
            |b| MediaPacket::decode(b),
        );
        check_round_trip(
            &DataSourceInfo {
                stream_infos: vec![StreamInfo {
                    stream_id: Some("video".to_string()),
                    stream_type: Some(StreamType::Video),
                    mine_type: Some("video/mp4".to_string()),
                    quality: Some("720p".to_string()),
                    language: Some("en".to_string()),
                    ..Default::default()
                }],
                content_length: Some(12345),
                time_ms: Some(60000),
                metadata: vec![KeyValue {
                    key: Some("m".to_string()),
                    value: Some("n".to_string()),
                    ..Default::default()
                }],
                status_code: Some(200),
                ..Default::default()
            },
            |m| m.encode(),
            |b| DataSourceInfo::decode(b),
        );
        check_round_trip(
            &DataError {
                code: Some(404),
                message: Some("not found".to_string()),
                details: Some("d".to_string()),
                ..Default::default()
            },
            |m| m.encode(),
            |b| DataError::decode(b),
        );
    }

    // From SabrWireInventoryFixtureTests.dataParamsFixture.
    #[test]
    fn data_params_fixture() {
        // Inventory: 1 url STRING req; 2 startPosition, 3 endPosition, 4 startTimeMs,
        // 5 length (INT64); 6 timeoutMs INT32; 7 selectStreamTypes List<StreamType>
        // repeated enum (unpacked); 8 headers, 9 options List<KeyValue>; 10 requestMethod STRING.
        // f1 0x0A len 9 "https://x". f2 0x10 10. f3 0x18 20. f4 0x20 30. f5 0x28 40.
        // f6 tag 0x30; 5000 = 8 + 39*128 -> 88 27. f7 tag 0x38, VIDEO=1 then AUDIO=2.
        // f8 tag 0x42 len 6: KeyValue{"h","1"} = 0A 01 68 12 01 31.
        // f9 tag 0x4A len 6: KeyValue{key "o", binaryValue [03]} = 0A 01 6F 1A 01 03.
        // f10 tag = 10<<3|2 = 0x52, len 3, "GET".
        let fixture: Vec<u8> = vec![
            0x0A, 0x09, 0x68, 0x74, 0x74, 0x70, 0x73, 0x3A, 0x2F, 0x2F, 0x78, 0x10, 0x0A, 0x18,
            0x14, 0x20, 0x1E, 0x28, 0x28, 0x30, 0x88, 0x27, 0x38, 0x01, 0x38, 0x02, 0x42, 0x06,
            0x0A, 0x01, 0x68, 0x12, 0x01, 0x31, 0x4A, 0x06, 0x0A, 0x01, 0x6F, 0x1A, 0x01, 0x03,
            0x52, 0x03, 0x47, 0x45, 0x54,
        ];
        check_fixture(
            &fixture,
            &DataParams {
                url: Some("https://x".to_string()),
                start_position: Some(10),
                end_position: Some(20),
                start_time_ms: Some(30),
                length: Some(40),
                timeout_ms: Some(5000),
                select_stream_types: vec![StreamType::Video, StreamType::Audio],
                headers: vec![KeyValue {
                    key: Some("h".to_string()),
                    value: Some("1".to_string()),
                    ..Default::default()
                }],
                options: vec![KeyValue {
                    key: Some("o".to_string()),
                    binary_value: Some(vec![0x03]),
                    ..Default::default()
                }],
                request_method: Some("GET".to_string()),
                ..Default::default()
            },
            |b| DataParams::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.mediaPacketFixture.
    #[test]
    fn media_packet_fixture() {
        // Inventory: 1 streamType StreamType; 2 startTimeMs; 4 durationMs; 5 totalDurations;
        // 6 offset; 7 sequenceNumber INT32; 8 data BYTES. (No field 3 in the inventory.)
        // f1 0x08, AUDIO=2. f2 0x10, 100. f4 tag 0x20; 200 = 72+1*128 -> C8 01.
        // f5 tag 0x28; 300 -> AC 02. f6 tag 0x30; 400 = 16+3*128 -> 90 03.
        // f7 tag 0x38; 5. f8 tag 0x42, len 3, 01 02 03.
        let fixture: Vec<u8> = vec![
            0x08, 0x02, 0x10, 0x64, 0x20, 0xC8, 0x01, 0x28, 0xAC, 0x02, 0x30, 0x90, 0x03, 0x38,
            0x05, 0x42, 0x03, 0x01, 0x02, 0x03,
        ];
        check_fixture(
            &fixture,
            &MediaPacket {
                stream_type: Some(StreamType::Audio),
                start_time_ms: Some(100),
                duration_ms: Some(200),
                total_durations: Some(300),
                offset: Some(400),
                sequence_number: Some(5),
                data: Some(vec![0x01, 0x02, 0x03]),
                ..Default::default()
            },
            |b| MediaPacket::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.streamInfoFixture.
    #[test]
    fn stream_info_fixture() {
        // Inventory: 1 streamId STRING req; 2 streamType req; 3 mineType; 4 quality; 5 language.
        // "audio" (5), AUDIO=2, "audio/mp4" (9), "128k" (4), "en" (2).
        let fixture: Vec<u8> = vec![
            0x0A, 0x05, 0x61, 0x75, 0x64, 0x69, 0x6F, 0x10, 0x02, 0x1A, 0x09, 0x61, 0x75, 0x64,
            0x69, 0x6F, 0x2F, 0x6D, 0x70, 0x34, 0x22, 0x04, 0x31, 0x32, 0x38, 0x6B, 0x2A, 0x02,
            0x65, 0x6E,
        ];
        check_fixture(
            &fixture,
            &StreamInfo {
                stream_id: Some("audio".to_string()),
                stream_type: Some(StreamType::Audio),
                mine_type: Some("audio/mp4".to_string()),
                quality: Some("128k".to_string()),
                language: Some("en".to_string()),
                ..Default::default()
            },
            |b| StreamInfo::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.dataSourceInfoFixture.
    #[test]
    fn data_source_info_fixture() {
        // Inventory: 1 streamInfos List<StreamInfo>; 2 contentLength INT64; 3 timeMs INT64;
        // 4 metadata List<KeyValue>; 5 statusCode INT32.
        // f1 0x0A len 30: StreamInfo{"video", VIDEO=1, "video/mp4", "720p", "en"} =
        //   0A 05 video | 10 01 | 1A 09 video/mp4 | 22 04 720p | 2A 02 en.
        // f2 0x10; 12345 = 57 + 96*128 -> B9 60. f3 0x18; 60000 -> E0 D4 03.
        // f4 tag 0x22 len 6: KeyValue{"m","n"}. f5 tag 0x28; 200 -> C8 01.
        let fixture: Vec<u8> = vec![
            0x0A, 0x1E, 0x0A, 0x05, 0x76, 0x69, 0x64, 0x65, 0x6F, 0x10, 0x01, 0x1A, 0x09, 0x76,
            0x69, 0x64, 0x65, 0x6F, 0x2F, 0x6D, 0x70, 0x34, 0x22, 0x04, 0x37, 0x32, 0x30, 0x70,
            0x2A, 0x02, 0x65, 0x6E, 0x10, 0xB9, 0x60, 0x18, 0xE0, 0xD4, 0x03, 0x22, 0x06, 0x0A,
            0x01, 0x6D, 0x12, 0x01, 0x6E, 0x28, 0xC8, 0x01,
        ];
        check_fixture(
            &fixture,
            &DataSourceInfo {
                stream_infos: vec![StreamInfo {
                    stream_id: Some("video".to_string()),
                    stream_type: Some(StreamType::Video),
                    mine_type: Some("video/mp4".to_string()),
                    quality: Some("720p".to_string()),
                    language: Some("en".to_string()),
                    ..Default::default()
                }],
                content_length: Some(12345),
                time_ms: Some(60000),
                metadata: vec![KeyValue {
                    key: Some("m".to_string()),
                    value: Some("n".to_string()),
                    ..Default::default()
                }],
                status_code: Some(200),
                ..Default::default()
            },
            |b| DataSourceInfo::decode(b),
            |m| m.encode(),
        );
    }

    // From SabrWireInventoryFixtureTests.dataErrorFixture.
    #[test]
    fn data_error_fixture() {
        // Inventory: 1 code INT32 req; 2 message STRING; 3 details STRING.
        // 404 = 20 + 3*128 -> 94 03. "nf", "d".
        let fixture: Vec<u8> = vec![0x08, 0x94, 0x03, 0x12, 0x02, 0x6E, 0x66, 0x1A, 0x01, 0x64];
        check_fixture(
            &fixture,
            &DataError {
                code: Some(404),
                message: Some("nf".to_string()),
                details: Some("d".to_string()),
                ..Default::default()
            },
            |b| DataError::decode(b),
            |m| m.encode(),
        );
    }
}
