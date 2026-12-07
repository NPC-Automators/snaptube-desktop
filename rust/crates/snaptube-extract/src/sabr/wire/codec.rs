//! Wave K4a - minimal protobuf wire runtime (the encoding Square Wire
//! implements), hand-written so the SABR schema needs no Square Wire
//! runtime dependency. See docs/EXTRACTOR-IMPL.md "Wave K4a".
//!
//! Wire types: VARINT = 0, FIXED64 = 1, LENGTH_DELIMITED = 2, FIXED32 = 5.
//! (Start/end-group types 3/4 are legacy and never produced by this
//! schema; [`WireReader::skip`] rejects them.)
//!
//! Signedness rules, matching ProtoAdapter semantics in the original:
//!  - INT32 / INT64 encode as plain varints of the sign-extended value
//!    (a negative INT32 therefore takes 10 bytes, as in protobuf).
//!  - UINT32 masks to 32 bits; UINT64 uses the raw 64-bit pattern.
//!  - SINT32 / SINT64 use zigzag.
//!  - FLOAT / DOUBLE are little-endian fixed32 / fixed64 of the raw bits.
//!
//! Note: the Kotlin original's `WireCodec.bytesEquals` / `bytesHash`
//! helpers are NOT ported - Rust's `Vec<u8>` `PartialEq` (and slice
//! hashing) already provide content equality/hash, so they would be
//! dead weight here.

use std::fmt;

use super::enums::SabrEnum;

pub const WIRETYPE_VARINT: i32 = 0;
pub const WIRETYPE_FIXED64: i32 = 1;
pub const WIRETYPE_LENGTH_DELIMITED: i32 = 2;
pub const WIRETYPE_FIXED32: i32 = 5;

/// Error type for malformed wire input (the Kotlin original throws
/// `IllegalArgumentException`; the message strings are kept verbatim).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WireError(pub String);

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WireError {}

pub type WireResult<T> = Result<T, WireError>;

/// Zigzag encode for SINT32: (v shl 1) xor (v shr 31), as an unsigned 32-bit pattern in a Long.
pub fn zigzag_encode32(value: i32) -> u64 {
    ((value.wrapping_shl(1) ^ (value >> 31)) as u32) as u64
}

/// Zigzag decode for SINT32 from a raw varint value.
pub fn zigzag_decode32(raw: u64) -> i32 {
    let v = raw as i32;
    (((v as u32) >> 1) as i32) ^ (-(v & 1))
}

/// Zigzag encode for SINT64.
pub fn zigzag_encode64(value: i64) -> i64 {
    value.wrapping_shl(1) ^ (value >> 63)
}

/// Zigzag decode for SINT64 from a raw varint value.
pub fn zigzag_decode64(raw: i64) -> i64 {
    (((raw as u64) >> 1) as i64) ^ (-(raw & 1))
}

/// Sequential protobuf writer over an in-memory buffer.
pub struct WireWriter {
    out: Vec<u8>,
}

impl Default for WireWriter {
    fn default() -> Self {
        Self::new()
    }
}

impl WireWriter {
    pub fn new() -> Self {
        WireWriter { out: Vec::new() }
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.out
    }

    /// Appends already-encoded bytes verbatim (used for preserved unknown fields).
    pub fn write_raw(&mut self, bytes: &[u8]) {
        self.out.extend_from_slice(bytes);
    }

    pub fn write_tag(&mut self, field_number: u32, wire_type: u32) {
        self.write_varint(((field_number as u64) << 3) | (wire_type as u64));
    }

    /// Unsigned 64-bit varint of the raw bit pattern of `value`.
    pub fn write_varint(&mut self, value: u64) {
        let mut v = value;
        loop {
            if (v & !0x7Fu64) == 0 {
                self.out.push(v as u8);
                return;
            }
            self.out.push(((v as u8) & 0x7F) | 0x80);
            v >>= 7;
        }
    }

    pub fn write_int32(&mut self, value: i32) {
        self.write_varint(value as i64 as u64);
    }

    pub fn write_int64(&mut self, value: i64) {
        self.write_varint(value as u64);
    }

    pub fn write_uint32(&mut self, value: i32) {
        self.write_varint((value as i64 & 0xFFFF_FFFF) as u64);
    }

    pub fn write_uint64(&mut self, value: i64) {
        self.write_varint(value as u64);
    }

    pub fn write_sint32(&mut self, value: i32) {
        self.write_varint(zigzag_encode32(value));
    }

    pub fn write_sint64(&mut self, value: i64) {
        self.write_varint(zigzag_encode64(value) as u64);
    }

    pub fn write_bool(&mut self, value: bool) {
        self.write_varint(if value { 1 } else { 0 });
    }

    pub fn write_enum<E: SabrEnum>(&mut self, value: E) {
        self.write_varint(value.value() as i64 as u64);
    }

    pub fn write_fixed32(&mut self, value: i32) {
        self.out.extend_from_slice(&(value as u32).to_le_bytes());
    }

    pub fn write_fixed64(&mut self, value: i64) {
        self.out.extend_from_slice(&(value as u64).to_le_bytes());
    }

    pub fn write_float(&mut self, value: f32) {
        self.write_fixed32(value.to_bits() as i32);
    }

    pub fn write_double(&mut self, value: f64) {
        self.write_fixed64(value.to_bits() as i64);
    }

    /// Length-delimited raw bytes (BYTES fields and embedded messages).
    pub fn write_bytes(&mut self, value: &[u8]) {
        self.write_varint(value.len() as u64);
        self.out.extend_from_slice(value);
    }

    pub fn write_string(&mut self, value: &str) {
        self.write_bytes(value.as_bytes());
    }

    /// An embedded message, given its already-encoded bytes.
    pub fn write_message(&mut self, encoded: &[u8]) {
        self.write_bytes(encoded);
    }
}

/// Sequential protobuf reader. Malformed input (truncation, overlong
/// varints, negative lengths, group wire types) returns a [`WireError`]
/// - decode never guesses.
pub struct WireReader<'a> {
    pub bytes: &'a [u8],
    pub pos: usize,
}

impl<'a> WireReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        WireReader { bytes, pos: 0 }
    }

    pub fn exhausted(&self) -> bool {
        self.pos >= self.bytes.len()
    }

    /// Reads a field tag (field number + wire type, still packed). Returns -1 at end of input.
    pub fn read_tag(&mut self) -> WireResult<i32> {
        if self.exhausted() {
            return Ok(-1);
        }
        Ok(self.read_varint()? as i32)
    }

    /// Unsigned 64-bit varint; at most 10 bytes.
    pub fn read_varint(&mut self) -> WireResult<u64> {
        let mut result: u64 = 0;
        let mut shift: u32 = 0;
        while shift < 70 {
            if self.pos >= self.bytes.len() {
                return Err(WireError(format!("truncated varint at {}", self.pos)));
            }
            let b = self.bytes[self.pos];
            self.pos += 1;
            result |= ((b & 0x7F) as u64) << shift;
            if (b & 0x80) == 0 {
                return Ok(result);
            }
            shift += 7;
        }
        Err(WireError("varint longer than 10 bytes".to_string()))
    }

    pub fn read_fixed32(&mut self) -> WireResult<i32> {
        if self.pos + 4 > self.bytes.len() {
            return Err(WireError(format!("truncated fixed32 at {}", self.pos)));
        }
        let mut result: i32 = 0;
        for i in 0..4 {
            result |= (self.bytes[self.pos] as i32) << (8 * i);
            self.pos += 1;
        }
        Ok(result)
    }

    pub fn read_fixed64(&mut self) -> WireResult<i64> {
        if self.pos + 8 > self.bytes.len() {
            return Err(WireError(format!("truncated fixed64 at {}", self.pos)));
        }
        let mut result: i64 = 0;
        for i in 0..8 {
            result |= (self.bytes[self.pos] as i64) << (8 * i);
            self.pos += 1;
        }
        Ok(result)
    }

    pub fn read_float(&mut self) -> WireResult<f32> {
        Ok(f32::from_bits(self.read_fixed32()? as u32))
    }

    pub fn read_double(&mut self) -> WireResult<f64> {
        Ok(f64::from_bits(self.read_fixed64()? as u64))
    }

    /// Reads a length-delimited value (BYTES / STRING / embedded message / packed repeated).
    pub fn read_bytes(&mut self) -> WireResult<Vec<u8>> {
        let len = self.read_varint()? as i64;
        if len < 0 || len > (self.bytes.len() - self.pos) as i64 {
            return Err(WireError(format!(
                "length-delimited field of {} bytes overruns input at {}",
                len, self.pos
            )));
        }
        let start = self.pos;
        self.pos += len as usize;
        Ok(self.bytes[start..self.pos].to_vec())
    }

    pub fn read_string(&mut self) -> WireResult<String> {
        // Kotlin's String(bytes, UTF_8) replaces malformed sequences
        // with U+FFFD; from_utf8_lossy matches that behaviour.
        Ok(String::from_utf8_lossy(&self.read_bytes()?).into_owned())
    }

    /// Skips one field value of the given wire type. Callers capture the
    /// skipped range (from the position before the tag was read) as the
    /// raw unknown-field bytes.
    pub fn skip(&mut self, wire_type: i32) -> WireResult<()> {
        match wire_type {
            WIRETYPE_VARINT => {
                self.read_varint()?;
            }
            WIRETYPE_FIXED64 => {
                if self.pos + 8 > self.bytes.len() {
                    return Err(WireError(format!(
                        "truncated fixed64 skip at {}",
                        self.pos
                    )));
                }
                self.pos += 8;
            }
            WIRETYPE_LENGTH_DELIMITED => {
                let len = self.read_varint()? as i64;
                if len < 0 || len > (self.bytes.len() - self.pos) as i64 {
                    return Err(WireError(format!(
                        "unknown-field length {} overruns input at {}",
                        len, self.pos
                    )));
                }
                self.pos += len as usize;
            }
            WIRETYPE_FIXED32 => {
                if self.pos + 4 > self.bytes.len() {
                    return Err(WireError(format!(
                        "truncated fixed32 skip at {}",
                        self.pos
                    )));
                }
                self.pos += 4;
            }
            _ => {
                return Err(WireError(format!(
                    "unsupported wire type {}",
                    wire_type
                )));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_edge_cases_round_trip() {
        // Canonical protobuf varint encodings (7 bits/byte, LE groups).
        let cases: &[(u64, &[u8])] = &[
            (0, &[0x00]),
            (1, &[0x01]),
            (127, &[0x7F]),
            (128, &[0x80, 0x01]),
            (300, &[0xAC, 0x02]),
            (16_383, &[0xFF, 0x7F]),
            (16_384, &[0x80, 0x80, 0x01]),
            (
                u64::MAX,
                &[0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01],
            ),
        ];
        for &(value, expected) in cases {
            let mut w = WireWriter::new();
            w.write_varint(value);
            assert_eq!(w.into_bytes(), expected, "encode of {value}");

            let mut r = WireReader::new(expected);
            assert_eq!(r.read_varint().unwrap(), value, "decode of {value}");
            assert!(r.exhausted());
        }
    }

    #[test]
    fn negative_int32_takes_ten_bytes() {
        // Sign-extended INT32: -1 is the all-ones 64-bit pattern.
        let mut w = WireWriter::new();
        w.write_int32(-1);
        let bytes = w.into_bytes();
        assert_eq!(bytes.len(), 10);
        assert_eq!(
            bytes,
            vec![0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x01]
        );
        let mut r = WireReader::new(&bytes);
        assert_eq!(r.read_varint().unwrap() as i64, -1);
    }

    #[test]
    fn uint32_masks_to_32_bits() {
        // -1 as UINT32 is 0xFFFFFFFF: a 5-byte varint, not 10.
        let mut w = WireWriter::new();
        w.write_uint32(-1);
        assert_eq!(w.into_bytes(), vec![0xFF, 0xFF, 0xFF, 0xFF, 0x0F]);
    }

    #[test]
    fn zigzag32_known_values() {
        assert_eq!(zigzag_encode32(0), 0);
        assert_eq!(zigzag_encode32(-1), 1);
        assert_eq!(zigzag_encode32(1), 2);
        assert_eq!(zigzag_encode32(-2), 3);
        assert_eq!(zigzag_encode32(i32::MAX), 0xFFFF_FFFE);
        assert_eq!(zigzag_encode32(i32::MIN), 0xFFFF_FFFF);
        for v in [0, -1, 1, -2, 2, 123_456, -123_456, i32::MAX, i32::MIN] {
            assert_eq!(zigzag_decode32(zigzag_encode32(v)), v);
        }
    }

    #[test]
    fn zigzag64_known_values() {
        assert_eq!(zigzag_encode64(0), 0);
        assert_eq!(zigzag_encode64(-1), 1);
        assert_eq!(zigzag_encode64(1), 2);
        assert_eq!(zigzag_encode64(-2), 3);
        assert_eq!(zigzag_encode64(i64::MIN), -1);
        assert_eq!(zigzag_encode64(i64::MAX), -2);
        for v in [0, -1, 1, -2, 2, i64::MAX, i64::MIN] {
            assert_eq!(zigzag_decode64(zigzag_encode64(v)), v);
        }
    }

    #[test]
    fn writer_reader_round_trip_all_kinds() {
        let mut w = WireWriter::new();
        w.write_tag(1, WIRETYPE_VARINT as u32);
        w.write_int32(137);
        w.write_tag(2, WIRETYPE_LENGTH_DELIMITED as u32);
        w.write_string("xt");
        w.write_tag(3, WIRETYPE_VARINT as u32);
        w.write_sint32(-3);
        w.write_tag(4, WIRETYPE_VARINT as u32);
        w.write_bool(true);
        w.write_tag(5, WIRETYPE_FIXED32 as u32);
        w.write_float(1.5);
        w.write_tag(6, WIRETYPE_FIXED64 as u32);
        w.write_double(-2.25);
        w.write_tag(7, WIRETYPE_LENGTH_DELIMITED as u32);
        w.write_bytes(&[0x01, 0xFE]);
        w.write_tag(8, WIRETYPE_FIXED32 as u32);
        w.write_fixed32(0x0BAD_F00D_u32 as i32);
        w.write_tag(9, WIRETYPE_FIXED64 as u32);
        w.write_fixed64(-9_876_543_210);
        w.write_tag(10, WIRETYPE_VARINT as u32);
        w.write_sint64(-42);
        let bytes = w.into_bytes();

        let mut r = WireReader::new(&bytes);
        assert_eq!(r.read_tag().unwrap(), (1 << 3) | WIRETYPE_VARINT);
        assert_eq!(r.read_varint().unwrap(), 137);
        assert_eq!(r.read_tag().unwrap(), (2 << 3) | WIRETYPE_LENGTH_DELIMITED);
        assert_eq!(r.read_string().unwrap(), "xt");
        assert_eq!(r.read_tag().unwrap(), (3 << 3) | WIRETYPE_VARINT);
        assert_eq!(zigzag_decode32(r.read_varint().unwrap()), -3);
        assert_eq!(r.read_tag().unwrap(), (4 << 3) | WIRETYPE_VARINT);
        assert_eq!(r.read_varint().unwrap(), 1);
        assert_eq!(r.read_tag().unwrap(), (5 << 3) | WIRETYPE_FIXED32);
        assert_eq!(r.read_float().unwrap(), 1.5);
        assert_eq!(r.read_tag().unwrap(), (6 << 3) | WIRETYPE_FIXED64);
        assert_eq!(r.read_double().unwrap(), -2.25);
        assert_eq!(r.read_tag().unwrap(), (7 << 3) | WIRETYPE_LENGTH_DELIMITED);
        assert_eq!(r.read_bytes().unwrap(), vec![0x01, 0xFE]);
        assert_eq!(r.read_tag().unwrap(), (8 << 3) | WIRETYPE_FIXED32);
        assert_eq!(r.read_fixed32().unwrap(), 0x0BAD_F00D_u32 as i32);
        assert_eq!(r.read_tag().unwrap(), (9 << 3) | WIRETYPE_FIXED64);
        assert_eq!(r.read_fixed64().unwrap(), -9_876_543_210);
        assert_eq!(r.read_tag().unwrap(), (10 << 3) | WIRETYPE_VARINT);
        assert_eq!(zigzag_decode64(r.read_varint().unwrap() as i64), -42);
        assert!(r.exhausted());
        // Tag at end of input is -1, not an error.
        assert_eq!(r.read_tag().unwrap(), -1);
    }

    #[test]
    fn write_raw_and_message() {
        let mut inner = WireWriter::new();
        inner.write_tag(1, WIRETYPE_VARINT as u32);
        inner.write_int64(7);
        let inner_bytes = inner.into_bytes();

        let mut w = WireWriter::new();
        w.write_tag(1, WIRETYPE_LENGTH_DELIMITED as u32);
        w.write_message(&inner_bytes);
        w.write_raw(&[0xAA, 0xBB]);
        // tag 0x0A, len 2, inner (08 07), then the raw tail verbatim.
        assert_eq!(w.into_bytes(), vec![0x0A, 0x02, 0x08, 0x07, 0xAA, 0xBB]);
    }

    #[test]
    fn truncated_varint_errors() {
        let mut r = WireReader::new(&[]);
        assert_eq!(
            r.read_varint().unwrap_err(),
            WireError("truncated varint at 0".to_string())
        );
        // Continuation bit set but input ends.
        let mut r = WireReader::new(&[0x80]);
        assert_eq!(
            r.read_varint().unwrap_err(),
            WireError("truncated varint at 1".to_string())
        );
    }

    #[test]
    fn overlong_varint_errors() {
        // Ten continuation bytes then a terminator: the 11th byte is never read.
        let bytes = [0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x80, 0x01];
        let mut r = WireReader::new(&bytes);
        assert_eq!(
            r.read_varint().unwrap_err(),
            WireError("varint longer than 10 bytes".to_string())
        );
    }

    #[test]
    fn truncated_fixed_errors() {
        let mut r = WireReader::new(&[0x01, 0x02, 0x03]);
        assert_eq!(
            r.read_fixed32().unwrap_err(),
            WireError("truncated fixed32 at 0".to_string())
        );
        let mut r = WireReader::new(&[0x01, 0x02, 0x03]);
        assert_eq!(
            r.read_fixed64().unwrap_err(),
            WireError("truncated fixed64 at 0".to_string())
        );
    }

    #[test]
    fn read_bytes_overrun_errors() {
        // Declared length 5, only 2 payload bytes present; pos is after the varint.
        let mut r = WireReader::new(&[0x05, 0x01, 0x02]);
        assert_eq!(
            r.read_bytes().unwrap_err(),
            WireError(
                "length-delimited field of 5 bytes overruns input at 1".to_string()
            )
        );
    }

    #[test]
    fn read_string_is_utf8_lossy() {
        // 0xFF is not valid UTF-8; Kotlin's String(bytes, UTF_8) and
        // from_utf8_lossy both substitute U+FFFD.
        let mut w = WireWriter::new();
        w.write_bytes(&[0x61, 0xFF, 0x62]);
        let bytes = w.into_bytes();
        let mut r = WireReader::new(&bytes);
        assert_eq!(r.read_string().unwrap(), "a\u{FFFD}b");
    }

    #[test]
    fn skip_all_wire_types() {
        let mut w = WireWriter::new();
        w.write_tag(1, WIRETYPE_VARINT as u32);
        w.write_varint(300);
        w.write_tag(2, WIRETYPE_FIXED64 as u32);
        w.write_fixed64(1);
        w.write_tag(3, WIRETYPE_LENGTH_DELIMITED as u32);
        w.write_bytes(&[9, 9, 9]);
        w.write_tag(4, WIRETYPE_FIXED32 as u32);
        w.write_fixed32(2);
        let bytes = w.into_bytes();

        let mut r = WireReader::new(&bytes);
        for _ in 0..4 {
            let tag = r.read_tag().unwrap();
            r.skip(tag & 7).unwrap();
        }
        assert!(r.exhausted());
    }

    #[test]
    fn skip_errors() {
        // Group wire types 3/4 (and anything unknown) are rejected.
        let mut r = WireReader::new(&[]);
        assert_eq!(
            r.skip(3).unwrap_err(),
            WireError("unsupported wire type 3".to_string())
        );
        let mut r = WireReader::new(&[0x01]);
        assert_eq!(
            r.skip(WIRETYPE_FIXED32).unwrap_err(),
            WireError("truncated fixed32 skip at 0".to_string())
        );
        let mut r = WireReader::new(&[0x01]);
        assert_eq!(
            r.skip(WIRETYPE_FIXED64).unwrap_err(),
            WireError("truncated fixed64 skip at 0".to_string())
        );
        // Length-delimited skip whose length overruns the input.
        let mut r = WireReader::new(&[0x05, 0x01]);
        assert_eq!(
            r.skip(WIRETYPE_LENGTH_DELIMITED).unwrap_err(),
            WireError("unknown-field length 5 overruns input at 1".to_string())
        );
    }
}
