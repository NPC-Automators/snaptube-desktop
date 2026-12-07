//! UMP stream reader, ported from the Kotlin `UmpStreamReader.kt`
//! (Wave K4b; original `o.sqb` over `o.bqa`, EXTRACTOR-RE.md sections
//! 7.1 and 8.1).

use std::io::{self, Read};

use crate::sabr::wire::ump_varint;

/// Wave K4b - one UMP part (port of `o.j28`): [`part_type`](UmpPart::part_type)
/// is the part-type id, `payload` the raw part bytes. The original also
/// carries the length as a separate field; here it is simply
/// `payload.len()`, as the task specifies. Equality compares the payload
/// by content.
///
/// The Kotlin property is named `type`; that is a Rust keyword, so the
/// field is named `part_type` here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UmpPart {
    pub part_type: i32,
    pub payload: Vec<u8>,
}

impl UmpPart {
    /// Kotlin's `length` getter: `payload.size`.
    pub fn length(&self) -> usize {
        self.payload.len()
    }
}

/// Wave K4b - UMP stream reader (port of `o.sqb` over `o.bqa`,
/// EXTRACTOR-RE.md sections 7.1 and 8.1).
///
/// Framing: parts are (varint type, varint length, payload) repeated until
/// EOF or truncation. The varint is the custom UMP varint (see
/// `ump_varint`); this reader reproduces `sqb.b()` semantics on top of the
/// buffered reader instead of re-decoding from a byte array, because the
/// original reads it incrementally from the stream.
pub struct UmpStreamReader<R: Read> {
    reader: BufferedReader<R>,
}

impl<R: Read> UmpStreamReader<R> {
    pub fn new(input: R) -> Self {
        UmpStreamReader {
            reader: BufferedReader::new(input),
        }
    }

    /// Port of `sqb.b()`: decode one UMP varint from the buffered reader.
    /// Returns -1 on EOF or insufficient bytes at any stage (which ends
    /// the parse loop in the original). The branch is chosen by the first
    /// byte exactly as in `ump_varint`; the bytes are consumed via the
    /// buffered reader and decoded by `ump_varint::decode` so the two
    /// implementations cannot drift.
    pub fn read_varint(&mut self) -> i32 {
        if !self.reader.ensure(1) {
            return -1;
        }
        let first = match self.reader.peek(0) {
            Ok(byte) => byte,
            Err(_) => return -1,
        };
        let count = match first {
            0..=127 => 1,
            128..=191 => 2,
            192..=223 => 3,
            224..=239 => 4,
            _ => 5,
        };
        if !self.reader.ensure(count) {
            return -1;
        }
        let bytes = match self.reader.consume(count) {
            Ok(bytes) => bytes,
            Err(_) => return -1,
        };
        match ump_varint::decode(&bytes, 0) {
            Some((value, _)) => value,
            None => -1,
        }
    }

    /// Port of `sqb.a(callback)`: emit parts until EOF/truncation.
    /// Either varint returning -1 stops the loop; a length of 0 emits an
    /// empty part; if the buffered reader cannot supply `length` bytes the
    /// loop returns silently (the truncated tail is dropped, no exception).
    /// A negative decoded length also stops the loop, matching the
    /// original's `iB2 >= 0` loop condition (a negative value there is
    /// indistinguishable from the -1 EOF case).
    pub fn read_parts(&mut self, mut on_part: impl FnMut(UmpPart)) {
        loop {
            if !self.reader.ensure(1) {
                return;
            }
            let part_type = self.read_varint();
            if part_type < 0 {
                return;
            }
            if !self.reader.ensure(1) {
                return;
            }
            let length = self.read_varint();
            if length < 0 {
                return;
            }
            if length == 0 {
                on_part(UmpPart {
                    part_type,
                    payload: Vec::new(),
                });
            } else if !self.reader.ensure(length as usize) {
                return;
            } else {
                match self.reader.consume(length as usize) {
                    Ok(payload) => on_part(UmpPart { part_type, payload }),
                    Err(_) => return,
                }
            }
        }
    }
}

/// Port of `o.bqa`: an internal buffered reader over the stream.
/// Initial buffer 65536 (`C.DEFAULT_BUFFER_SEGMENT_SIZE` in the
/// decompile); fill compacts the unconsumed tail to offset 0 and grows
/// the buffer to max(2x current, used + need) when free space is short.
struct BufferedReader<R: Read> {
    input: R,
    buffer: Vec<u8>,
    /// bqa.c - read position
    start: usize,
    /// bqa.d - write position
    end: usize,
}

impl<R: Read> BufferedReader<R> {
    fn new(input: R) -> Self {
        BufferedReader {
            input,
            buffer: vec![0; 65536],
            start: 0,
            end: 0,
        }
    }

    fn available(&self) -> usize {
        self.end - self.start
    }

    /// bqa.a(n): ensure at least `n` buffered bytes; false at EOF.
    fn ensure(&mut self, n: usize) -> bool {
        if self.available() < n {
            self.fill(n - self.available());
        }
        self.available() >= n
    }

    /// bqa.b(off): peek the unsigned byte at `offset`.
    fn peek(&mut self, offset: usize) -> io::Result<u8> {
        if !self.ensure(offset + 1) {
            return Err(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "End of stream reached while peeking.",
            ));
        }
        Ok(self.buffer[self.start + offset])
    }

    /// bqa.c(n): consume and return `n` bytes.
    fn consume(&mut self, n: usize) -> io::Result<Vec<u8>> {
        if n == 0 {
            return Ok(Vec::new());
        }
        if self.ensure(n) {
            let out = self.buffer[self.start..self.start + n].to_vec();
            self.start += n;
            return Ok(out);
        }
        Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("Expected {n} bytes, but reached end of stream."),
        ))
    }

    /// bqa.d(need): compact, grow if needed, then read until `need` bytes
    /// arrive or EOF.
    fn fill(&mut self, need: usize) {
        if self.start > 0 {
            let used = self.end - self.start;
            if used > 0 {
                self.buffer.copy_within(self.start..self.end, 0);
            }
            self.end = used;
            self.start = 0;
        }
        if self.buffer.len() - self.end < need {
            let new_len = (self.buffer.len() * 2).max(self.end + need);
            self.buffer.resize(new_len, 0);
        }
        let mut got = 0;
        while got < need {
            match self.input.read(&mut self.buffer[self.end..]) {
                // Ok(0) is EOF (Kotlin's read returning -1); a read error
                // also stops the fill, surfacing as EOF via `ensure`.
                Ok(0) | Err(_) => return,
                Ok(read) => {
                    self.end += read;
                    got += read;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    // -- fixture helpers --------------------------------------------------

    fn ump_part(part_type: i32, payload: &[u8]) -> Vec<u8> {
        let mut out = ump_varint::encode(part_type).unwrap();
        out.extend_from_slice(&ump_varint::encode(payload.len() as i32).unwrap());
        out.extend_from_slice(payload);
        out
    }

    fn ump_stream(parts: &[Vec<u8>]) -> Vec<u8> {
        let mut out = Vec::new();
        for part in parts {
            out.extend_from_slice(part);
        }
        out
    }

    /// A reader that returns at most `max_chunk` bytes per read (port of
    /// the Kotlin test's `ChunkedInputStream`).
    struct ChunkedReader {
        data: Vec<u8>,
        pos: usize,
        max_chunk: usize,
    }

    impl ChunkedReader {
        fn new(data: Vec<u8>, max_chunk: usize) -> Self {
            ChunkedReader {
                data,
                pos: 0,
                max_chunk,
            }
        }
    }

    impl Read for ChunkedReader {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            if self.pos >= self.data.len() {
                return Ok(0);
            }
            let n = out
                .len()
                .min(self.max_chunk)
                .min(self.data.len() - self.pos);
            out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            Ok(n)
        }
    }

    // -- UmpStreamReader ---------------------------------------------------

    #[test]
    fn reader_parses_exact_part_sequence() {
        // The Kotlin test uses FormatInitializationMetadata(video_id = "x")
        // .encode() as the first payload; those bytes are the protobuf
        // encoding of field 1 (length-delimited) holding "x".
        let payload_a: Vec<u8> = vec![0x0A, 0x01, b'x'];
        let stream = ump_stream(&[
            ump_part(42, &payload_a),
            ump_part(21, &[1, 10, 20, 30]),
            ump_part(67, &[]),
        ]);
        let mut parts: Vec<UmpPart> = Vec::new();
        UmpStreamReader::new(Cursor::new(stream)).read_parts(|part| parts.push(part));
        assert_eq!(3, parts.len());
        assert_eq!(
            UmpPart {
                part_type: 42,
                payload: payload_a
            },
            parts[0]
        );
        assert_eq!(
            UmpPart {
                part_type: 21,
                payload: vec![1, 10, 20, 30]
            },
            parts[1]
        );
        assert_eq!(67, parts[2].part_type);
        assert_eq!(0, parts[2].payload.len());
    }

    #[test]
    fn reader_drops_truncated_tail() {
        let good = ump_part(42, &[1, 2, 3]);
        let mut truncated = ump_varint::encode(21).unwrap();
        truncated.extend_from_slice(&ump_varint::encode(100).unwrap());
        truncated.extend_from_slice(&(0..10).map(|i| i as u8).collect::<Vec<u8>>());
        let mut stream = good;
        stream.extend_from_slice(&truncated);
        let mut parts: Vec<UmpPart> = Vec::new();
        UmpStreamReader::new(Cursor::new(stream)).read_parts(|part| parts.push(part));
        assert_eq!(
            vec![UmpPart {
                part_type: 42,
                payload: vec![1, 2, 3]
            }],
            parts
        );
    }

    #[test]
    fn reader_handles_tiny_chunks_and_buffer_growth() {
        let big_payload: Vec<u8> = (0..100_000).map(|i| (i % 251) as u8).collect();
        let stream = ump_stream(&[ump_part(21, &big_payload), ump_part(22, &[7])]);
        let mut parts: Vec<UmpPart> = Vec::new();
        UmpStreamReader::new(ChunkedReader::new(stream, 3)).read_parts(|part| parts.push(part));
        assert_eq!(2, parts.len());
        assert_eq!(big_payload, parts[0].payload);
        assert_eq!(
            UmpPart {
                part_type: 22,
                payload: vec![7]
            },
            parts[1]
        );
    }

    #[test]
    fn reader_varint_matches_wire_codec() {
        for value in [
            0,
            1,
            127,
            128,
            300,
            16_383,
            16_384,
            2_097_151,
            2_097_152,
            268_435_455,
        ] {
            let mut reader = UmpStreamReader::new(Cursor::new(ump_varint::encode(value).unwrap()));
            assert_eq!(value, reader.read_varint(), "varint {value}");
        }
        let mut empty = UmpStreamReader::new(Cursor::new(Vec::<u8>::new()));
        assert_eq!(-1, empty.read_varint());
    }
}
