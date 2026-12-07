//! Wave K4a - the custom UMP varint (EXTRACTOR-RE.md s7.1, decompiled
//! `o.sqb.b`). This is NOT the protobuf varint: the branch is chosen by
//! the leading bits of the first byte and the payload bits accumulate
//! little-endian-style for the 1-4 byte forms:
//!
//!  - b0 < 128:  1 byte,  value = b0
//!  - b0 < 192:  2 bytes, value = (b0 and 63) + b1 * 64
//!  - b0 < 224:  3 bytes, value = (b0 and 31) + b1 * 32 + b2 * 8192
//!  - b0 < 240:  4 bytes, value = (b0 and 15) + b1 * 16 + b2 * 4096 + b3 * 1048576
//!  - else:      5 bytes, big-endian shift loop `v = (v shl 8) or b[i]`
//!               over all 5 bytes, with Java/Kotlin Int wrap semantics.
//!
//! All byte reads are unsigned. Insufficient bytes at any stage make the
//! original return -1 (which ends its parse loop); [`decode`] returns
//! `None` instead, so callers can distinguish "no value" from a decoded -1.
//!
//! ENCODER ASYMMETRY (documented, deliberate): [`encode`] produces the
//! minimal branch encoding consistent with the decoder for values
//! 0..268435455 (the 4-byte maximum). The 5-byte branch is only reachable
//! for values whose first byte is >= 240; following the decoder's shift
//! loop, the encoder emits it for negative Ints down to -268435456
//! (unsigned pattern >= 0xF0000000): a 0xF0 lead byte followed by the
//! value's 32-bit big-endian pattern (the lead byte is shifted out of the
//! 32-bit result by the loop, exactly as in the original). Values in
//! [268435456, 0xF0000000) - i.e. positive values above the 4-byte max
//! whose top byte would be < 240 - cannot be represented in this scheme
//! and [`encode`] returns an error for them. In practice the original
//! only ever frames part types and payload lengths (small non-negative
//! values), and this port only DECODES server streams; the encoder
//! exists for tests/fixtures.

use super::codec::{WireError, WireResult};

/// Largest value the 2-byte form holds: 63 + 255 * 64.
pub const MAX_2_BYTE: i32 = 16383;

/// Largest value the 3-byte form holds: 31 + 255 * 32 + 255 * 8192.
pub const MAX_3_BYTE: i32 = 2_097_151;

/// Largest value the 4-byte form holds: 15 + 255 * 16 + 255 * 4096 + 255 * 1048576.
pub const MAX_4_BYTE: i32 = 268_435_455;

/// Smallest (most negative) Int encodable via the 5-byte form: unsigned 0xF0000000.
pub const MIN_5_BYTE: i32 = -268_435_456;

fn u(bytes: &[u8], index: usize) -> i32 {
    bytes[index] as i32
}

/// Decodes one UMP varint at `offset`. Returns (value, bytesConsumed),
/// or `None` when the input ends before the selected branch is complete
/// (the original's -1 case).
pub fn decode(bytes: &[u8], offset: usize) -> Option<(i32, usize)> {
    if offset >= bytes.len() {
        return None;
    }
    let b0 = u(bytes, offset);
    if b0 < 128 {
        Some((b0, 1))
    } else if b0 < 192 {
        if offset + 2 > bytes.len() {
            return None;
        }
        Some(((b0 & 63) + u(bytes, offset + 1) * 64, 2))
    } else if b0 < 224 {
        if offset + 3 > bytes.len() {
            return None;
        }
        Some((
            (b0 & 31) + u(bytes, offset + 1) * 32 + u(bytes, offset + 2) * 8192,
            3,
        ))
    } else if b0 < 240 {
        if offset + 4 > bytes.len() {
            return None;
        }
        Some((
            (b0 & 15)
                + u(bytes, offset + 1) * 16
                + u(bytes, offset + 2) * 4096
                + u(bytes, offset + 3) * 1048576,
            4,
        ))
    } else {
        if offset + 5 > bytes.len() {
            return None;
        }
        let mut v: i32 = 0;
        for i in 0..5 {
            v = v.wrapping_shl(8) | u(bytes, offset + i);
        }
        Some((v, 5))
    }
}

/// Encodes `value` in the minimal branch form. Returns an error for
/// values in (MAX_4_BYTE, MIN_5_BYTE) unsigned terms - see the asymmetry
/// note above.
pub fn encode(value: i32) -> WireResult<Vec<u8>> {
    if (0..=127).contains(&value) {
        Ok(vec![value as u8])
    } else if (128..=MAX_2_BYTE).contains(&value) {
        Ok(vec![
            (128 | (value & 63)) as u8,
            ((value as u32) >> 6) as u8,
        ])
    } else if ((MAX_2_BYTE + 1)..=MAX_3_BYTE).contains(&value) {
        Ok(vec![
            (192 | (value & 31)) as u8,
            (((value as u32) >> 5) & 0xFF) as u8,
            ((value as u32) >> 13) as u8,
        ])
    } else if ((MAX_3_BYTE + 1)..=MAX_4_BYTE).contains(&value) {
        Ok(vec![
            (224 | (value & 15)) as u8,
            (((value as u32) >> 4) & 0xFF) as u8,
            (((value as u32) >> 12) & 0xFF) as u8,
            ((value as u32) >> 20) as u8,
        ])
    } else if (MIN_5_BYTE..=-1).contains(&value) {
        Ok(vec![
            0xF0,
            ((value as u32) >> 24) as u8,
            ((value as u32) >> 16) as u8,
            ((value as u32) >> 8) as u8,
            value as u8,
        ])
    } else {
        Err(WireError(format!(
            "UMP varint cannot represent {}: above the 4-byte maximum {} and below the 5-byte floor 0xF0000000 (see UmpVarint docs)",
            value, MAX_4_BYTE
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ump_varint_one_byte_branch() {
        // b0 < 128: value is b0 itself.
        assert_eq!(decode(&[0x00], 0), Some((0, 1)));
        assert_eq!(decode(&[0x05], 0), Some((5, 1)));
        assert_eq!(decode(&[0x7F], 0), Some((127, 1)));
        assert_eq!(encode(0).unwrap(), vec![0x00]);
        assert_eq!(encode(127).unwrap(), vec![0x7F]);
    }

    #[test]
    fn ump_varint_two_byte_branch() {
        // value = (b0 and 63) + b1 * 64. 128 = 0 + 2*64 -> b0 = 128|0 = 0x80, b1 = 0x02.
        assert_eq!(decode(&[0x80, 0x02], 0), Some((128, 2)));
        assert_eq!(encode(128).unwrap(), vec![0x80, 0x02]);
        // Max: 16383 = 63 + 255*64 -> b0 = 128|63 = 0xBF, b1 = 0xFF.
        assert_eq!(decode(&[0xBF, 0xFF], 0), Some((16383, 2)));
        assert_eq!(encode(16383).unwrap(), vec![0xBF, 0xFF]);
        // Mid: 1000 = 40 + 15*64 -> b0 = 128|40 = 0xA8, b1 = 0x0F.
        assert_eq!(decode(&[0xA8, 0x0F], 0), Some((1000, 2)));
        assert_eq!(encode(1000).unwrap(), vec![0xA8, 0x0F]);
    }

    #[test]
    fn ump_varint_three_byte_branch() {
        // value = (b0 and 31) + b1 * 32 + b2 * 8192. 16384 = 0 + 0 + 2*8192 -> b0 = 192|0 = 0xC0, b1 = 0, b2 = 2.
        assert_eq!(decode(&[0xC0, 0x00, 0x02], 0), Some((16384, 3)));
        assert_eq!(encode(16384).unwrap(), vec![0xC0, 0x00, 0x02]);
        // Max: 2097151 = 31 + 255*32 + 255*8192 -> b0 = 192|31 = 0xDF, b1 = b2 = 0xFF.
        assert_eq!(decode(&[0xDF, 0xFF, 0xFF], 0), Some((2097151, 3)));
        assert_eq!(encode(2097151).unwrap(), vec![0xDF, 0xFF, 0xFF]);
    }

    #[test]
    fn ump_varint_four_byte_branch() {
        // value = (b0 and 15) + b1 * 16 + b2 * 4096 + b3 * 1048576.
        // 2097152 = 2 * 1048576 -> b0 = 224|0 = 0xE0, b1 = b2 = 0, b3 = 2.
        assert_eq!(decode(&[0xE0, 0x00, 0x00, 0x02], 0), Some((2097152, 4)));
        assert_eq!(encode(2097152).unwrap(), vec![0xE0, 0x00, 0x00, 0x02]);
        // Max: 268435455 = 15 + 255*16 + 255*4096 + 255*1048576 -> b0 = 224|15 = 0xEF, rest 0xFF.
        assert_eq!(
            decode(&[0xEF, 0xFF, 0xFF, 0xFF], 0),
            Some((268435455, 4))
        );
        assert_eq!(
            encode(268435455).unwrap(),
            vec![0xEF, 0xFF, 0xFF, 0xFF]
        );
    }

    #[test]
    fn ump_varint_five_byte_branch() {
        // Big-endian shift loop over all 5 bytes with Int wrap: the lead
        // byte is shifted out of the 32-bit result, bytes 1..4 are the
        // value's big-endian pattern. 0xF0000000 as Int = -268435456.
        assert_eq!(
            decode(&[0xF0, 0xF0, 0x00, 0x00, 0x00], 0),
            Some((-268435456, 5))
        );
        assert_eq!(
            encode(-268435456).unwrap(),
            vec![0xF0, 0xF0, 0x00, 0x00, 0x00]
        );
        // All-0xFF: loop yields 0xFFFFFFFF = -1. The decoder accepts any
        // lead byte >= 240 (here 0xFF); the encoder emits its canonical
        // 0xF0 lead for the same value.
        assert_eq!(decode(&[0xFF, 0xFF, 0xFF, 0xFF, 0xFF], 0), Some((-1, 5)));
        assert_eq!(
            encode(-1).unwrap(),
            vec![0xF0, 0xFF, 0xFF, 0xFF, 0xFF]
        );
        assert_eq!(decode(&encode(-1).unwrap(), 0), Some((-1, 5)));
    }

    #[test]
    fn ump_varint_encoder_rejects_unrepresentable_values() {
        // (4-byte max, 5-byte floor): no branch can hold these (see UmpVarint docs).
        assert_eq!(
            encode(268435456).unwrap_err(),
            WireError(
                "UMP varint cannot represent 268435456: above the 4-byte maximum 268435455 and below the 5-byte floor 0xF0000000 (see UmpVarint docs)"
                    .to_string()
            )
        );
        assert!(encode(i32::MAX).is_err());
        assert!(encode(-268435457).is_err());
    }

    #[test]
    fn ump_varint_insufficient_bytes_returns_null() {
        assert_eq!(decode(&[], 0), None);
        assert_eq!(decode(&[0x80], 0), None); // 2-byte branch, 1 byte present
        assert_eq!(decode(&[0xC0, 0x00], 0), None); // 3-byte branch, 2 present
        assert_eq!(decode(&[0xE0, 0x00, 0x00], 0), None); // 4-byte branch, 3 present
        assert_eq!(decode(&[0xF0, 0x01, 0x02, 0x03], 0), None); // 5-byte branch, 4 present
        assert_eq!(decode(&[0x05], 1), None); // offset at end
    }

    #[test]
    fn ump_varint_decode_honours_offset() {
        // Two junk bytes, then the 2-byte encoding of 128 (0x80, 0x02).
        assert_eq!(decode(&[0x09, 0x09, 0x80, 0x02], 2), Some((128, 2)));
    }

    #[test]
    fn ump_varint_round_trips_across_branches() {
        for v in [
            0, 1, 127, 128, 1000, 16383, 16384, 100_000, 2097151, 2097152, 268435455, -1,
            -268435456,
        ] {
            let encoded = encode(v).unwrap();
            assert_eq!(
                decode(&encoded, 0),
                Some((v, encoded.len())),
                "round trip of {v}"
            );
        }
    }
}
