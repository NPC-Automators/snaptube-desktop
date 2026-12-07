//! UMP session state, ported from the Kotlin `SabrState.kt` (Wave K4b;
//! originals `o.xrb`, `o.b75`, `o.go6`, `o.ho6`, `o.fq1`, `o.ln6`,
//! `o.xi9`; EXTRACTOR-RE.md sections 7.2-7.4 and 8.1). The wire layer
//! (message codecs) is R6 (`super::wire`); this file is the stateful
//! dispatcher and per-format bookkeeping above it.
//!
//! One structural adaptation: Kotlin's `UmpSessionState` owns a
//! callback and fires it from inside `dispatch`. Here the state holds
//! NO callback — `dispatch` and `register_format` RETURN the
//! [`SessionEvent`]s they produce, and the caller delivers them in
//! order through [`deliver_events`]. The observable callback sequence
//! is identical to the Kotlin one. On a handler error, `dispatch`
//! returns `Err(e)`; the caller delivers
//! `SessionEvent::Error(state.wrap(&e))` BEFORE propagating the error,
//! mirroring Kotlin's `wrap -> callback.onError -> throw` sequence
//! (for a [`UmpException`], `wrap` is the identity, so the delivered
//! error and the propagated error are the same value).

use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::fmt;

use crate::sabr::ump::UmpPart;
use crate::sabr::wire::{
    BufferedRange, FormatId, FormatInitializationMetadata, MediaHeader, NextRequestPolicy,
    PlaybackCookie, SabrContext, SabrContextSendingPolicy, SabrContextUpdate,
    SabrContextUpdateWritePolicy, SabrError, SabrRedirect, SnackbarMessage, StreamProtectionStatus,
    TimeRange, WireError,
};

// ---------------------------------------------------------------------
// UmpException (port of com.mobiuspace.youtube.ump.UmpException)
// ---------------------------------------------------------------------

/// Port of `com.mobiuspace.youtube.ump.UmpException`: an I/O-style
/// exception carrying an `error_code`. The Kotlin constructors are
/// (code, message), (code, message, cause) and (code, cause) where the
/// message is taken from the cause; the first two collapse into
/// [`UmpException::new`] here and the last is
/// [`UmpException::from_cause`]. Rust has no cause chain on this type,
/// so the cause survives only as its `Display` text in `message`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UmpException {
    pub error_code: i32,
    pub message: String,
}

impl UmpException {
    /// Kotlin `(errorCode, message[, cause])` constructor.
    pub fn new(error_code: i32, message: impl Into<String>) -> Self {
        UmpException {
            error_code,
            message: message.into(),
        }
    }

    /// Kotlin `(errorCode, cause)` constructor: the message is the
    /// cause's message (its `Display` here).
    pub fn from_cause(error_code: i32, cause: &(dyn std::error::Error + 'static)) -> Self {
        UmpException {
            error_code,
            message: cause.to_string(),
        }
    }
}

impl fmt::Display for UmpException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for UmpException {}

/// A wire decode failure inside a dispatch handler. Kotlin's Square
/// Wire `decode` throws an `IOException`, which `xrb.g` wraps as
/// `UmpException(-5, cause)` for the callback while the original
/// exception is rethrown; in this typed port the wrapped `-5` value is
/// the error itself (see the module doc).
fn decode_error(e: &WireError) -> UmpException {
    UmpException::from_cause(-5, e)
}

// ---------------------------------------------------------------------
// ln6 - MediaHeader start/duration derivation (EXTRACTOR-RE.md s8.1)
// ---------------------------------------------------------------------

/// `ln6.b` (Kotlin extension `MediaHeader.startMsComputed`):
/// `start_ms` if present, else `(time_range.start / timescale) * 1000`
/// with integer division BEFORE the multiply, truncated to `i32`. Any
/// failure (null time_range, null timescale, division by zero) yields 0.
pub fn media_header_start_ms(header: &MediaHeader) -> i32 {
    if let Some(start_ms) = header.start_ms {
        return start_ms;
    }
    let Some(range) = &header.time_range else {
        return 0;
    };
    let (Some(timescale), Some(start)) = (range.timescale, range.start) else {
        return 0;
    };
    if timescale == 0 {
        return 0;
    }
    ((start / i64::from(timescale)) * 1000) as i32
}

/// `ln6.a` (Kotlin extension `MediaHeader.durationMsComputed`):
/// `duration_ms` if present, else `(time_range.duration / timescale)
/// * 1000` with integer division BEFORE the multiply. Any failure
/// yields 0.
pub fn media_header_duration_ms(header: &MediaHeader) -> i64 {
    if let Some(duration_ms) = header.duration_ms {
        return i64::from(duration_ms);
    }
    let Some(range) = &header.time_range else {
        return 0;
    };
    let (Some(timescale), Some(duration)) = (range.timescale, range.duration) else {
        return 0;
    };
    if timescale == 0 {
        return 0;
    }
    (duration / i64::from(timescale)) * 1000
}

// ---------------------------------------------------------------------
// go6 - one media block (header metadata + appended media bytes)
// ---------------------------------------------------------------------

/// Port of `o.go6` ("MediaSequence" in its `toString`). Field letters
/// of the original are noted per field. Media bytes arrive as appended
/// chunks (one per part 21) and are kept in arrival order.
///
/// Kotlin's `MediaBlock` has identity equality; the derived
/// `PartialEq` here compares every field including the appended
/// chunks, which is the closest value semantics available. (No `Eq`:
/// the wire `FormatId`/`TimeRange` types are `PartialEq` only.)
#[derive(Clone, Debug, PartialEq)]
pub struct MediaBlock {
    pub header_id: i32,              // a
    pub itag: i32,                   // b
    pub format_id: Option<FormatId>, // c
    pub start_ms: i32,               // d
    pub duration_ms: i64,            // e
    pub sequence_number: i64,        // f
    pub start_data_range: i64,       // g
    pub content_length: i64,         // h
    chunks: Vec<Vec<u8>>,            // i (lazily created in the original)
    pub is_init_seg: bool,           // j
    pub time_range: Option<TimeRange>, // k
}

impl MediaBlock {
    /// The Kotlin primary constructor (all header fields; chunks start
    /// empty).
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        header_id: i32,
        itag: i32,
        format_id: Option<FormatId>,
        start_ms: i32,
        duration_ms: i64,
        sequence_number: i64,
        start_data_range: i64,
        content_length: i64,
        is_init_seg: bool,
        time_range: Option<TimeRange>,
    ) -> Self {
        MediaBlock {
            header_id,
            itag,
            format_id,
            start_ms,
            duration_ms,
            sequence_number,
            start_data_range,
            content_length,
            chunks: Vec::new(),
            is_init_seg,
            time_range,
        }
    }

    /// Port of `xrb.r(MediaHeader)`: null numeric fields default to 0,
    /// `is_init_seg` to false.
    pub fn from_header(header: &MediaHeader) -> MediaBlock {
        MediaBlock {
            header_id: header.header_id.unwrap_or(0),
            itag: header.itag.unwrap_or(0),
            format_id: header.format_id.clone(),
            start_ms: media_header_start_ms(header),
            duration_ms: media_header_duration_ms(header),
            sequence_number: header.sequence_number.unwrap_or(0),
            start_data_range: header.start_data_range.unwrap_or(0),
            content_length: header.content_length.unwrap_or(0),
            chunks: Vec::new(),
            is_init_seg: header.is_init_seg.unwrap_or(false),
            time_range: header.time_range.clone(),
        }
    }

    /// go6.a: append one media-data chunk.
    pub fn append(&mut self, bytes: &[u8]) {
        self.chunks.push(bytes.to_vec());
    }

    /// go6.c: the appended chunks, in arrival order (empty if none).
    pub fn chunks(&self) -> Vec<&[u8]> {
        self.chunks.iter().map(Vec::as_slice).collect()
    }

    /// go6.f/g: all appended bytes concatenated.
    pub fn bytes(&self) -> Vec<u8> {
        let total: usize = self.chunks.iter().map(Vec::len).sum();
        let mut out = Vec::with_capacity(total);
        for chunk in &self.chunks {
            out.extend_from_slice(chunk);
        }
        out
    }
}

impl MediaBlock {
    /// go6.compareTo: by sequence number. (An inherent method, not
    /// `Ord`: `Ord` would require `Eq`, which the wire `FormatId` /
    /// `TimeRange` field types do not implement.)
    pub fn compare_to(&self, other: &Self) -> Ordering {
        self.sequence_number.cmp(&other.sequence_number)
    }
}

impl fmt::Display for MediaBlock {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "MediaSequence{{headerId={}, itag={}, formatId={:?}, startMs={}, \
             durationMs={}, sequenceNumber={}, startDataRange={}, \
             contentLength={}, isInitSeg={}}}",
            self.header_id,
            self.itag,
            self.format_id,
            self.start_ms,
            self.duration_ms,
            self.sequence_number,
            self.start_data_range,
            self.content_length,
            self.is_init_seg
        )
    }
}

/// Port of `o.ho6`: sequential reader over one [`MediaBlock`]. The
/// header's `content_length` is authoritative for
/// [`MediaBlockReader::remaining`] — NOT the sum of the buffered chunk
/// bytes (EXTRACTOR-RE.md section 7.4).
///
/// Kotlin's reader snapshots the block's chunk list at construction;
/// this reader owns the block, which has the same effect for reads
/// (chunks appended to the original block afterwards are not seen).
pub struct MediaBlockReader {
    block: MediaBlock,
    chunk_index: usize,
    chunk_offset: usize,
    consumed: i64, // ho6.e
}

impl MediaBlockReader {
    pub fn new(block: MediaBlock) -> Self {
        MediaBlockReader {
            block,
            chunk_index: 0,
            chunk_offset: 0,
            consumed: 0,
        }
    }

    /// ho6.d: bytes remaining per the header's content_length.
    pub fn remaining(&self) -> i64 {
        self.block.content_length - self.consumed
    }

    /// ho6.b: whether anything remains per the header.
    pub fn has_remaining(&self) -> bool {
        self.remaining() > 0
    }

    pub fn consumed_bytes(&self) -> i64 {
        self.consumed
    }

    /// ho6.c: copy bytes into `dst` (from offset 0, up to `dst.len()`
    /// bytes), across chunk boundaries. Returns -1 when the header
    /// says the block is exhausted (consumed >= contentLength), when
    /// `dst` is empty, or when no buffered byte could be copied.
    pub fn read_into(&mut self, dst: &mut [u8]) -> i32 {
        if self.consumed >= self.block.content_length || dst.is_empty() {
            return -1;
        }
        let mut copied = 0usize;
        let mut want = dst.len();
        let mut pos = 0usize;
        while want > 0 {
            let Some(chunk_len) = self.current_chunk().map(<[u8]>::len) else {
                break;
            };
            let avail = chunk_len - self.chunk_offset;
            if avail == 0 {
                self.advance_chunk();
            } else {
                let n = want.min(avail);
                let offset = self.chunk_offset;
                dst[pos..pos + n].copy_from_slice(
                    &self.block.chunks[self.chunk_index][offset..offset + n],
                );
                copied += n;
                pos += n;
                want -= n;
                self.consumed += n as i64;
                self.chunk_offset += n;
                if self.chunk_offset >= chunk_len {
                    self.advance_chunk();
                }
            }
        }
        if copied == 0 {
            -1
        } else {
            copied as i32
        }
    }

    /// ho6.e: skip up to `n` bytes across chunks; returns the number
    /// actually skipped (limited by the buffered bytes, as in the
    /// original, whose loop is bounded by the chunk list, not by
    /// content_length, beyond the entry check).
    pub fn skip(&mut self, n: i64) -> i64 {
        if n <= 0 || self.consumed >= self.block.content_length {
            return 0;
        }
        let mut skipped = 0i64;
        let mut want = n;
        while want > 0 {
            let Some(chunk_len) = self.current_chunk().map(<[u8]>::len) else {
                break;
            };
            let avail = (chunk_len - self.chunk_offset) as i64;
            if avail == 0 {
                self.advance_chunk();
            } else {
                let step = want.min(avail);
                self.chunk_offset += step as usize;
                skipped += step;
                self.consumed += step;
                want -= step;
                if self.chunk_offset >= chunk_len {
                    self.advance_chunk();
                }
            }
        }
        skipped
    }

    fn current_chunk(&self) -> Option<&[u8]> {
        self.block.chunks.get(self.chunk_index).map(Vec::as_slice)
    }

    fn advance_chunk(&mut self) {
        self.chunk_index += 1;
        self.chunk_offset = 0;
    }
}

// ---------------------------------------------------------------------
// fq1 - one consumed (buffered) range of a format (s8.1, exact)
// ---------------------------------------------------------------------

/// Port of `o.fq1`. Comparable by `start_seq`. There is no
/// init-segment special-casing: an init block produces a range from
/// its header's start/duration like any other block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConsumedRange {
    pub start_time_ms: i64, // a
    pub duration_ms: i64,   // b
    pub start_seq: i64,     // c
    pub end_seq: i64,       // d
}

impl ConsumedRange {
    /// fq1.g: end time in ms.
    pub fn end_time_ms(&self) -> i64 {
        self.start_time_ms + self.duration_ms
    }

    /// fq1.d(seq): this range covers `seq`.
    pub fn covers(&self, seq: i64) -> bool {
        (self.start_seq..=self.end_seq).contains(&seq)
    }

    /// fq1.b(seq): `seq` is the immediately-next sequence after this
    /// range. (Kotlin `endSeq + 1` wraps on overflow; `wrapping_add`
    /// keeps that.)
    pub fn is_next(&self, seq: i64) -> bool {
        self.end_seq.wrapping_add(1) == seq
    }

    /// fq1.a(block): extend this range with `block`.
    pub fn extend(&mut self, block: &MediaBlock) {
        self.end_seq = self.end_seq.max(block.sequence_number);
        self.duration_ms = self.duration_ms.max(
            (i64::from(block.start_ms).max(0) + block.duration_ms.max(0)) - self.start_time_ms,
        );
    }

    /// fq1.h(next): merge an adjacent range into this one.
    pub fn merge(&mut self, next: &ConsumedRange) {
        self.end_seq = self.end_seq.max(next.end_seq);
        self.duration_ms = (self.end_time_ms().max(next.end_time_ms()) - self.start_time_ms).max(0);
    }

    /// fq1.f(block): start/duration clamped at 0; both sequence bounds
    /// = the block's sequence.
    pub fn from_block(block: &MediaBlock) -> Self {
        ConsumedRange {
            start_time_ms: i64::from(block.start_ms).max(0),
            duration_ms: block.duration_ms.max(0),
            start_seq: block.sequence_number,
            end_seq: block.sequence_number,
        }
    }
}

/// fq1.compareTo: by startSeq.
impl Ord for ConsumedRange {
    fn cmp(&self, other: &Self) -> Ordering {
        self.start_seq.cmp(&other.start_seq)
    }
}

impl PartialOrd for ConsumedRange {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl fmt::Display for ConsumedRange {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ConsumedRange{{startTimeMs={}, durationMs={}, startSeq={}, endSeq={}}}",
            self.start_time_ms, self.duration_ms, self.start_seq, self.end_seq
        )
    }
}

// ---------------------------------------------------------------------
// b75 - per-format state
// ---------------------------------------------------------------------

/// Port of `o.b75`: pending media blocks by header id plus the sorted,
/// merged list of consumed ranges for one format. Created only from a
/// [`FormatInitializationMetadata`] (xrb.E); the registry keeps the
/// first metadata per format key.
///
/// Kotlin exposes the pending/consumed lists only through methods
/// returning live references; the accessors here return clones, so a
/// caller holding a range or block does not observe later mutation.
#[derive(Clone, Debug)]
pub struct FormatState {
    pub format_id: Option<FormatId>, // a
    pub end_time_ms: i64,            // b
    pub mime_type: Option<String>,   // c
    /// d: the final-sequence threshold (`FormatInitializationMetadata.field4`).
    pub field4: i32,
    /// e: written externally by the request helper after each parse
    /// (its current player_time_ms).
    pub player_time_external: i64,
    /// f: anchor sequence — the first completed block's sequence,
    /// while still 0.
    pub anchor_seq: i64,
    pub video_id: Option<String>, // i
    pending: Vec<(i32, MediaBlock)>, // g (Kotlin LinkedHashMap: insertion-ordered)
    consumed: Vec<ConsumedRange>, // h
}

impl FormatState {
    pub fn new(metadata: FormatInitializationMetadata) -> Self {
        FormatState {
            format_id: metadata.format_id,
            end_time_ms: i64::from(metadata.end_time_ms.unwrap_or(0)),
            mime_type: metadata.mime_type,
            field4: metadata.field4.unwrap_or(0),
            player_time_external: 0,
            anchor_seq: 0,
            video_id: metadata.video_id,
            pending: Vec::new(),
            consumed: Vec::new(),
        }
    }

    /// b75.l: the video-format test (MimeTypes.BASE_TYPE_VIDEO is the
    /// literal "video").
    pub fn is_video(&self) -> bool {
        self.mime_type
            .as_deref()
            .is_some_and(|mime| mime.contains("video"))
    }

    /// b75.b: register a pending block under its header id (an
    /// existing entry under the same id is replaced, keeping its
    /// insertion position, as in the Kotlin LinkedHashMap).
    pub fn register_block(&mut self, header_id: i32, block: MediaBlock) {
        if let Some(entry) = self.pending.iter_mut().find(|(id, _)| *id == header_id) {
            entry.1 = block;
        } else {
            self.pending.push((header_id, block));
        }
    }

    /// b75.i: look up a pending block by header id.
    pub fn pending_block(&self, header_id: i32) -> Option<&MediaBlock> {
        self.pending
            .iter()
            .find(|(id, _)| *id == header_id)
            .map(|(_, block)| block)
    }

    /// Mutable lookup by header id (the part-21 handler appends media
    /// bytes to the live block, as in Kotlin).
    pub fn pending_block_mut(&mut self, header_id: i32) -> Option<&mut MediaBlock> {
        self.pending
            .iter_mut()
            .find(|(id, _)| *id == header_id)
            .map(|(_, block)| block)
    }

    /// b75.e(seq): whether any pending block has this sequence number
    /// (linear scan).
    pub fn has_pending_seq(&self, seq: i32) -> bool {
        self.pending
            .iter()
            .any(|(_, block)| block.sequence_number == i64::from(seq))
    }

    /// b75.d(headerId): promote the pending block for `header_id`
    /// into the consumed ranges.
    pub fn promote(&mut self, header_id: i32) {
        if let Some(block) = self.pending_block(header_id).cloned() {
            self.promote_block(Some(&block));
        }
    }

    /// b75.a(block), synchronized in the original: skip if a consumed
    /// range already covers the block's sequence; else extend the
    /// range for which this sequence is next; else append a new range;
    /// then sort + merge neighbours. Note the pending entry is NOT
    /// removed — the original's pending map is only cleared at reset.
    pub fn promote_block(&mut self, block: Option<&MediaBlock>) {
        let Some(block) = block else {
            return;
        };
        let seq = block.sequence_number;
        if self.consumed.iter().any(|range| range.covers(seq)) {
            return;
        }
        if let Some(next) = self.consumed.iter_mut().find(|range| range.is_next(seq)) {
            next.extend(block);
        } else {
            self.consumed.push(ConsumedRange::from_block(block));
        }
        self.merge_consumed();
    }

    /// b75.m: sort by startSeq and merge neighbours where
    /// prev.endSeq + 1 >= next.startSeq.
    fn merge_consumed(&mut self) {
        if self.consumed.len() <= 1 {
            return;
        }
        self.consumed.sort();
        let mut i = 0;
        while i + 1 < self.consumed.len() {
            if self.consumed[i].end_seq.wrapping_add(1) >= self.consumed[i + 1].start_seq {
                let next = self.consumed.remove(i + 1);
                self.consumed[i].merge(&next);
            } else {
                i += 1;
            }
        }
    }

    /// b75.c(z): clear pending blocks and the anchor; with `full`,
    /// also clear consumed ranges.
    pub fn clear_for_reset(&mut self, full: bool) {
        self.pending.clear();
        self.anchor_seq = 0;
        if full {
            self.consumed.clear();
        }
    }

    /// b75.g: the consumed ranges, sorted by startSeq (clones; see the
    /// type doc).
    pub fn consumed_ranges_sorted(&self) -> Vec<ConsumedRange> {
        let mut ranges = self.consumed.clone();
        ranges.sort();
        ranges
    }

    /// b75.h: the consumed range with the highest endSeq, or None.
    pub fn highest_consumed_range(&self) -> Option<ConsumedRange> {
        self.consumed.iter().max_by_key(|range| range.end_seq).cloned()
    }

    /// b75.j: pending blocks sorted by sequence number.
    pub fn pending_sorted(&self) -> Vec<MediaBlock> {
        let mut blocks: Vec<MediaBlock> =
            self.pending.iter().map(|(_, block)| block.clone()).collect();
        blocks.sort_by_key(|block| block.sequence_number);
        blocks
    }

    /// The pending blocks by header id, in insertion order.
    pub fn pending_blocks(&self) -> Vec<(i32, MediaBlock)> {
        self.pending.clone()
    }

    /// b75.k: pending non-empty and its highest-sequence block's
    /// sequence == field4.
    pub fn has_last_sequence(&self) -> bool {
        let sorted = self.pending_sorted();
        sorted
            .last()
            .is_some_and(|block| block.sequence_number == i64::from(self.field4))
    }

    /// b75.f: the request-side BufferedRange projection of every
    /// consumed range.
    pub fn buffered_ranges(&self) -> Vec<BufferedRange> {
        self.consumed_ranges_sorted()
            .iter()
            .map(|range| self.to_buffered_range(range))
            .collect()
    }

    /// b75.n(range): one range's projection.
    pub fn to_buffered_range(&self, range: &ConsumedRange) -> BufferedRange {
        BufferedRange {
            format_id: self.format_id.clone(),
            start_time_ms: Some(range.start_time_ms),
            duration_ms: Some(range.duration_ms),
            start_segment_index: Some(Self::clamp_to_int(range.start_seq)),
            end_segment_index: Some(Self::clamp_to_int(range.end_seq)),
            time_range: Some(TimeRange {
                start: Some(range.start_time_ms),
                duration: Some(range.duration_ms),
                timescale: Some(1000),
                unknown_fields: Vec::new(),
            }),
            ..Default::default()
        }
    }

    /// b75.o(long): clamp to i32 range. Overflow maps to
    /// `com.google.protobuf.h0.READ_DONE` in the decompile; that
    /// constant's class is outside the filtered set, and the only
    /// value consistent with the `j > Int.MAX_VALUE` branch is
    /// Int.MAX_VALUE itself, so overflow clamps to i32::MAX
    /// (documented interpretation — see docs/EXTRACTOR-IMPL.md).
    /// Underflow maps to i32::MIN, as written in b75.java.
    pub fn clamp_to_int(value: i64) -> i32 {
        if value > i64::from(i32::MAX) {
            i32::MAX
        } else if value < i64::from(i32::MIN) {
            i32::MIN
        } else {
            value as i32
        }
    }
}

// ---------------------------------------------------------------------
// xrb - parser + session state
// ---------------------------------------------------------------------

/// Callback interface mirroring `xrb.a`. The original's
/// `d(NextRequestPolicy)` has no counterpart here: the policy is
/// folded into stored state (playback_cookie / backoff_time_ms) and
/// consumed from there, exactly as the original helper does (its `d()`
/// is an empty stub).
///
/// Events reach the callback by being RETURNED from
/// [`UmpSessionState::dispatch`] / [`UmpSessionState::register_format`]
/// and delivered through [`deliver_events`]; see the module doc.
pub trait UmpSessionCallback {
    /// xrb.a.a: a handler failed; receives the wrapped exception (see
    /// dispatch).
    fn on_error(&mut self, e: &UmpException);

    /// xrb.a.b: a SabrRedirect was stored.
    fn on_redirect(&mut self, url: &str);

    /// xrb.a.c: a block was promoted for this format (end-of-media).
    fn on_format_ready(&mut self, format: &FormatState);

    /// xrb.a.e: the full format list after a
    /// FormatInitializationMetadata part.
    fn on_formats_changed(&mut self, formats: &[FormatState]);
}

/// One callback notification, returned from dispatch in place of the
/// Kotlin state's direct callback invocation (see the module doc).
/// `FormatReady`/`FormatsChanged` carry clones: Kotlin passes the live
/// `FormatState` objects, so a callback there observes later mutation
/// of the same objects; here it observes the state as of the event.
#[derive(Clone, Debug)]
pub enum SessionEvent {
    Error(UmpException),
    Redirect(String),
    FormatReady(FormatState),
    FormatsChanged(Vec<FormatState>),
}

/// Deliver `events` to `callback`, in order — the exact sequence the
/// Kotlin state's own callback invocations would have produced.
pub fn deliver_events(events: &[SessionEvent], callback: &mut dyn UmpSessionCallback) {
    for event in events {
        match event {
            SessionEvent::Error(e) => callback.on_error(e),
            SessionEvent::Redirect(url) => callback.on_redirect(url),
            SessionEvent::FormatReady(format) => callback.on_format_ready(format),
            SessionEvent::FormatsChanged(formats) => callback.on_formats_changed(formats),
        }
    }
}

/// Port of `o.xrb`: the UMP part dispatcher plus all session state.
/// Field letters of the original are noted per property. Unlike the
/// Kotlin class there is NO callback field (see the module doc).
#[derive(Clone, Debug)]
pub struct UmpSessionState {
    /// a: formats by key "itag;last_modified", insertion-ordered.
    pub formats: Vec<(String, FormatState)>,

    /// b: pending header map, header_id to format key.
    pub pending_header: HashMap<i32, String>,

    /// c: sequence numbers consulted by the F() dedup check in the
    /// part-20 handler. DEAD IN THE ORIGINAL: no writer to this map
    /// exists in xrb.java (EXTRACTOR-RE.md section 7.6), so the F()
    /// branch never fires there; the map and the check are kept for
    /// fidelity. (A Vec of pairs stands in for the Kotlin map because
    /// the wire `FormatId` is not `Hash`.)
    pub seen_seq_check: Vec<(FormatId, HashSet<i64>)>,

    /// d: registered SABR contexts by type.
    pub contexts: HashMap<i32, SabrContextUpdate>,

    /// e: active (send-by-default) context types.
    pub active_context_types: HashSet<i32>,

    // f in the original is the callback — absent here by design.

    /// g: protectCode from StreamProtectionStatus; -1 until one arrives.
    pub protect_code: i32,

    /// h: last SabrRedirect url.
    pub redirect_url: Option<String>,

    /// i: last NextRequestPolicy playback_cookie (whole object).
    pub playback_cookie: Option<PlaybackCookie>,

    /// j: backoff_time_ms from the last NextRequestPolicy that carried one.
    pub backoff_time_ms: i32,

    /// k: the video format's end_time_ms when > 0 (written in E(); no
    /// reader in xrb.java).
    pub video_end_time_ms: i64,
}

impl Default for UmpSessionState {
    /// Kotlin's field initializers: protectCode starts at -1, the
    /// rest empty/zero/null.
    fn default() -> Self {
        UmpSessionState {
            formats: Vec::new(),
            pending_header: HashMap::new(),
            seen_seq_check: Vec::new(),
            contexts: HashMap::new(),
            active_context_types: HashSet::new(),
            protect_code: -1,
            redirect_url: None,
            playback_cookie: None,
            backoff_time_ms: 0,
            video_end_time_ms: 0,
        }
    }
}

impl UmpSessionState {
    pub fn new() -> Self {
        Self::default()
    }

    /// xrb.i(formatId): the format key. (Kotlin's `formatKey` uses the
    /// nullable fields directly, printing "null" for an absent one;
    /// every caller in xrb passes a fully-populated id, and this port
    /// formats the `Option`s the same way via their unwrapped values
    /// when present and the literal `null` when absent.)
    pub fn format_key(&self, format_id: &FormatId) -> String {
        fn show_i32(value: Option<i32>) -> String {
            value.map_or_else(|| "null".to_string(), |v| v.to_string())
        }
        fn show_i64(value: Option<i64>) -> String {
            value.map_or_else(|| "null".to_string(), |v| v.to_string())
        }
        format!(
            "{};{}",
            show_i32(format_id.itag),
            show_i64(format_id.last_modified)
        )
    }

    /// xrb.j: snapshot list of all formats (clones, insertion order).
    pub fn formats_list(&self) -> Vec<FormatState> {
        self.formats.iter().map(|(_, format)| format.clone()).collect()
    }

    /// Look up a format by key.
    pub fn format_by_key(&self, key: &str) -> Option<&FormatState> {
        self.formats
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, format)| format)
    }

    /// xrb.F: the (dead-in-original) seen-sequence check against map c.
    pub fn seen_seq_check(&self, format_id: &FormatId, seq: Option<i64>) -> bool {
        let Some(seq) = seq else {
            return false;
        };
        self.seen_seq_check
            .iter()
            .find(|(id, _)| id == format_id)
            .is_some_and(|(_, set)| set.contains(&seq))
    }

    /// xrb.f: whether the format already has a pending block with this
    /// sequence. (Kotlin narrows the Long sequence with `toInt()`;
    /// `as i32` truncates identically.)
    pub fn has_pending_seq(&self, format: &FormatState, seq: i64) -> bool {
        format.has_pending_seq(seq as i32)
    }

    /// xrb.a(): streamer-context projection — contexts whose type is
    /// active. (The Rust wire name for Kotlin's nested
    /// `StreamerContext.SabrContext` is [`SabrContext`].)
    pub fn sabr_contexts_for_request(&self) -> Vec<SabrContext> {
        let mut out = Vec::new();
        for update in self.contexts.values() {
            if let Some(type_) = update.r#type {
                if self.active_context_types.contains(&type_) {
                    out.push(SabrContext {
                        r#type: Some(type_),
                        value: update.value.clone(),
                        unknown_fields: Vec::new(),
                    });
                }
            }
        }
        out
    }

    /// xrb.b(): context types that are registered but NOT active.
    pub fn unsent_sabr_context_types(&self) -> Vec<i32> {
        let mut out = Vec::new();
        for update in self.contexts.values() {
            if let Some(type_) = update.r#type {
                if !self.active_context_types.contains(&type_) {
                    out.push(type_);
                }
            }
        }
        out
    }

    /// xrb.c() = d(false): per-response reset; consumed ranges and
    /// contexts survive.
    pub fn reset_for_next_response(&mut self) {
        self.reset(false);
    }

    /// d(true): additionally drops contexts, active types and consumed
    /// ranges.
    pub fn full_reset(&mut self) {
        self.reset(true);
    }

    /// xrb.d(z).
    pub fn reset(&mut self, full: bool) {
        self.protect_code = -1;
        self.redirect_url = None;
        self.playback_cookie = None;
        self.pending_header.clear();
        self.backoff_time_ms = 0;
        for (_, format) in &mut self.formats {
            format.clear_for_reset(full);
        }
        if full {
            self.contexts.clear();
            self.active_context_types.clear();
        }
    }

    /// xrb.g: wrap a handler exception (UmpException passes through;
    /// anything else becomes -5). Every error this port's handlers
    /// produce is already a UmpException — non-Ump failures (wire
    /// decode errors, null dereferences) are converted to their -5
    /// wrapped form at the failure site — so this is the identity
    /// here, kept for the dispatch contract.
    pub fn wrap(&self, e: &UmpException) -> UmpException {
        e.clone()
    }

    /// xrb.E: create the FormatState for a
    /// FormatInitializationMetadata (first wins). Fires no callback in
    /// the original, so the returned event list is always empty; the
    /// FormatsChanged event is produced by the part-42 handler after
    /// calling this.
    pub fn register_format(
        &mut self,
        metadata: FormatInitializationMetadata,
    ) -> Vec<SessionEvent> {
        let Some(format_id) = &metadata.format_id else {
            return Vec::new();
        };
        let key = self.format_key(format_id);
        if self.format_by_key(&key).is_some() {
            return Vec::new();
        }
        let state = FormatState::new(metadata);
        if state.is_video() && state.end_time_ms > 0 {
            self.video_end_time_ms = state.end_time_ms;
        }
        self.formats.push((key, state));
        Vec::new()
    }

    /// xrb.y(part): the part-type dispatch (11 ids; anything else is
    /// ignored). On a handler error the Kotlin original delivers
    /// `wrap(e)` via `onError` and then rethrows the original
    /// exception; here `dispatch` returns `Err(e)` and the caller
    /// delivers `SessionEvent::Error(self.wrap(&e))` before
    /// propagating — the same observable sequence (see the module
    /// doc).
    pub fn dispatch(&mut self, part: &UmpPart) -> Result<Vec<SessionEvent>, UmpException> {
        let payload = &part.payload;
        let mut events = Vec::new();
        let result = match part.part_type {
            20 => self.on_media_header(payload),
            21 => self.on_media_data(payload),
            22 => self.on_end_of_media(payload, &mut events),
            35 => self.on_next_request_policy(payload),
            42 => self.on_format_init(payload, &mut events),
            43 => self.on_redirect(payload, &mut events),
            44 => self.on_sabr_error(payload),
            57 => self.on_context_update(payload),
            58 => self.on_protection_status(payload),
            59 => self.on_context_sending_policy(payload),
            67 => self.on_snackbar(payload),
            _ => Ok(()), // logged "Unknown part type" in the original; ignored here
        };
        result.map(|()| events)
    }

    /// xi9 over the CURRENT state: the snapshot the request helper
    /// builds after one response parse (see [`UmpResponseSummary`]).
    pub fn summary(&self) -> UmpResponseSummary {
        UmpResponseSummary::new(
            self.formats_list(),
            self.protect_code,
            self.redirect_url.clone(),
            self.playback_cookie.clone(),
        )
    }

    /// The primary format of the current state (xi9.e semantics; see
    /// [`UmpResponseSummary::primary_format`]).
    pub fn primary_format(&self) -> Option<&FormatState> {
        self.formats
            .iter()
            .find(|(_, format)| format.is_video())
            .or_else(|| self.formats.last())
            .map(|(_, format)| format)
    }

    /// The primary format's pending blocks, sorted by sequence.
    pub fn pending_of_primary(&self) -> Vec<MediaBlock> {
        self.primary_format()
            .map(FormatState::pending_sorted)
            .unwrap_or_default()
    }

    /// The helper's empty-response test, over the current state.
    pub fn is_empty(&self) -> bool {
        self.formats.is_empty() || self.pending_of_primary().is_empty()
    }

    /// The primary format has its last sequence pending.
    pub fn has_last_sequence(&self) -> bool {
        self.primary_format()
            .is_some_and(FormatState::has_last_sequence)
    }

    /// The primary format's end_time_ms, 0 when there is no format.
    pub fn primary_end_time_ms(&self) -> i64 {
        self.primary_format().map_or(0, |format| format.end_time_ms)
    }

    fn format_index(&self, key: &str) -> Option<usize> {
        self.formats.iter().position(|(k, _)| k == key)
    }

    /// w(): MediaHeader to pending media block, with the two-level dedup.
    fn on_media_header(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let header = MediaHeader::decode(payload).map_err(|e| decode_error(&e))?;
        let Some(format_id) = &header.format_id else {
            return Ok(());
        };
        let Some(header_id) = header.header_id else {
            return Ok(());
        };
        let key = self.format_key(format_id);
        let Some(index) = self.format_index(&key) else {
            return Ok(());
        };
        self.pending_header.insert(header_id, key);
        let duplicate = header.sequence_number.is_some_and(|seq| {
            self.has_pending_seq(&self.formats[index].1, seq)
                || self.seen_seq_check(format_id, Some(seq))
        });
        if !duplicate {
            let block = MediaBlock::from_header(&header);
            self.formats[index].1.register_block(header_id, block);
        }
        Ok(())
    }

    /// v(): raw media data — byte 0 is the header id, the rest is
    /// media bytes (o.b71). An empty payload indexes past the end in
    /// the original (a handler failure); here it produces the -5
    /// wrapped form directly.
    fn on_media_data(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let Some((&first, rest)) = payload.split_first() else {
            return Err(UmpException::new(-5, "media data part is empty"));
        };
        let header_id = i32::from(first);
        let Some(key) = self.pending_header.get(&header_id).cloned() else {
            return Ok(());
        };
        let Some(index) = self.format_index(&key) else {
            return Ok(());
        };
        if let Some(block) = self.formats[index].1.pending_block_mut(header_id) {
            block.append(rest);
        }
        Ok(())
    }

    /// s(): end-of-media — promote the block, set the anchor, fire
    /// onFormatReady.
    fn on_end_of_media(
        &mut self,
        payload: &[u8],
        events: &mut Vec<SessionEvent>,
    ) -> Result<(), UmpException> {
        let Some(&first) = payload.first() else {
            return Err(UmpException::new(-5, "end-of-media part is empty"));
        };
        let header_id = i32::from(first);
        let Some(key) = self.pending_header.remove(&header_id) else {
            return Ok(());
        };
        let Some(index) = self.format_index(&key) else {
            return Ok(());
        };
        let block_seq = self.formats[index]
            .1
            .pending_block(header_id)
            .map(|block| block.sequence_number);
        self.formats[index].1.promote(header_id);
        if let Some(seq) = block_seq {
            if self.formats[index].1.anchor_seq == 0 {
                self.formats[index].1.anchor_seq = seq;
            }
        }
        events.push(SessionEvent::FormatReady(self.formats[index].1.clone()));
        Ok(())
    }

    /// x(): NextRequestPolicy — cookie stored wholesale; backoff only
    /// if non-null. No callback.
    fn on_next_request_policy(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let policy = NextRequestPolicy::decode(payload).map_err(|e| decode_error(&e))?;
        self.playback_cookie = policy.playback_cookie;
        if let Some(backoff) = policy.backoff_time_ms {
            self.backoff_time_ms = backoff;
        }
        Ok(())
    }

    /// u(): FormatInitializationMetadata — create the format (first
    /// wins), then notify the full list.
    fn on_format_init(
        &mut self,
        payload: &[u8],
        events: &mut Vec<SessionEvent>,
    ) -> Result<(), UmpException> {
        let metadata =
            FormatInitializationMetadata::decode(payload).map_err(|e| decode_error(&e))?;
        self.register_format(metadata);
        events.push(SessionEvent::FormatsChanged(self.formats_list()));
        Ok(())
    }

    /// z(): SabrRedirect — empty url is a -2 error; else store + notify.
    fn on_redirect(
        &mut self,
        payload: &[u8],
        events: &mut Vec<SessionEvent>,
    ) -> Result<(), UmpException> {
        let redirect = SabrRedirect::decode(payload).map_err(|e| decode_error(&e))?;
        let Some(url) = redirect.url.filter(|url| !url.is_empty()) else {
            return Err(UmpException::new(-2, "redirect url is empty"));
        };
        self.redirect_url = Some(url.clone());
        events.push(SessionEvent::Redirect(url));
        Ok(())
    }

    /// t(): SabrError — always throws -1 with "[code] type". (Kotlin
    /// string templates render a null field as "null".)
    fn on_sabr_error(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let error = SabrError::decode(payload).map_err(|e| decode_error(&e))?;
        let code = error
            .code
            .map_or_else(|| "null".to_string(), |code| code.to_string());
        let type_ = error.r#type.as_deref().unwrap_or("null");
        Err(UmpException::new(-1, format!("[{code}] {type_}")))
    }

    /// B(): SabrContextUpdate — register/update per write policy and
    /// send-by-default.
    fn on_context_update(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let update = SabrContextUpdate::decode(payload).map_err(|e| decode_error(&e))?;
        let Some(type_) = update.r#type else {
            return Ok(());
        };
        if update.value.is_none() {
            return Ok(());
        }
        let Some(write_policy) = update.write_policy else {
            return Ok(());
        };
        if write_policy == SabrContextUpdateWritePolicy::SabrContextWritePolicyKeepExisting
            && self.contexts.contains_key(&type_)
        {
            return Ok(());
        }
        let send_by_default = update.send_by_default == Some(true);
        self.contexts.insert(type_, update);
        if send_by_default {
            self.active_context_types.insert(type_);
        }
        Ok(())
    }

    /// D(): StreamProtectionStatus — store the protect code. (Kotlin
    /// dereferences the nullable status with `!!`; a null status is a
    /// handler failure, surfaced here in its -5 wrapped form.)
    fn on_protection_status(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let status = StreamProtectionStatus::decode(payload).map_err(|e| decode_error(&e))?;
        let Some(status) = status.status else {
            return Err(UmpException::new(
                -5,
                "StreamProtectionStatus.status must not be null",
            ));
        };
        self.protect_code = status;
        Ok(())
    }

    /// A(): SabrContextSendingPolicy — apply start/stop/discard to
    /// the context sets.
    fn on_context_sending_policy(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        let policy =
            SabrContextSendingPolicy::decode(payload).map_err(|e| decode_error(&e))?;
        for type_ in &policy.start_policy {
            self.active_context_types.insert(*type_);
        }
        for type_ in &policy.stop_policy {
            self.active_context_types.remove(type_);
        }
        for type_ in &policy.discard_policy {
            self.contexts.remove(type_);
        }
        Ok(())
    }

    /// C(): SnackbarMessage — log-only in the original; decoded, then
    /// a no-op.
    fn on_snackbar(&mut self, payload: &[u8]) -> Result<(), UmpException> {
        SnackbarMessage::decode(payload).map_err(|e| decode_error(&e))?;
        Ok(())
    }
}

// ---------------------------------------------------------------------
// xi9 - immutable parsed-response summary
// ---------------------------------------------------------------------

/// Port of `o.xi9`: a snapshot of the session state taken after one
/// response parse (built by the request helper). Method letters of
/// the original are noted per member.
#[derive(Clone, Debug)]
pub struct UmpResponseSummary {
    pub formats: Vec<FormatState>, // a / b()
    pub protect_code: i32,         // b / c()
    pub redirect_url: Option<String>, // c
    pub playback_cookie: Option<PlaybackCookie>, // d
}

impl UmpResponseSummary {
    pub fn new(
        formats: Vec<FormatState>,
        protect_code: i32,
        redirect_url: Option<String>,
        playback_cookie: Option<PlaybackCookie>,
    ) -> Self {
        UmpResponseSummary {
            formats,
            protect_code,
            redirect_url,
            playback_cookie,
        }
    }

    /// xi9.h (lazy e in the original): a redirect url is present and
    /// non-empty.
    pub fn has_redirect(&self) -> bool {
        self.redirect_url
            .as_deref()
            .is_some_and(|url| !url.is_empty())
    }

    /// xi9.e: the primary format — the first video format, else the
    /// LAST list element. (On an empty list the original throws via
    /// its list helper; this port returns None and
    /// [`UmpResponseSummary::is_empty`] covers that case.)
    pub fn primary_format(&self) -> Option<&FormatState> {
        self.formats
            .iter()
            .find(|format| format.is_video())
            .or_else(|| self.formats.last())
    }

    /// xi9.d: the primary format's pending blocks, sorted by sequence.
    pub fn pending_of_primary(&self) -> Vec<MediaBlock> {
        self.primary_format()
            .map(FormatState::pending_sorted)
            .unwrap_or_default()
    }

    /// xi9.f: the helper's empty-response test.
    pub fn is_empty(&self) -> bool {
        self.formats.is_empty() || self.pending_of_primary().is_empty()
    }

    /// xi9.g: the primary format has its last sequence pending.
    pub fn has_last_sequence(&self) -> bool {
        self.primary_format()
            .is_some_and(FormatState::has_last_sequence)
    }

    /// The primary format's end_time_ms (b75.b of xi9.e), 0 when there
    /// is no format.
    pub fn primary_end_time_ms(&self) -> i64 {
        self.primary_format().map_or(0, |format| format.end_time_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sabr::ump::UmpStreamReader;
    use crate::sabr::wire::ump_varint;
    use std::io::Cursor;

    // -- fixture helpers --------------------------------------------------
    // (Same shapes as the Kotlin SabrUmpTransportTests helpers.)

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

    fn format_id() -> FormatId {
        FormatId {
            itag: Some(137),
            last_modified: Some(123),
            ..Default::default()
        }
    }

    fn fim_part(field4: i32, mime_type: &str) -> Vec<u8> {
        ump_part(
            42,
            &FormatInitializationMetadata {
                video_id: Some("vid1".to_string()),
                format_id: Some(format_id()),
                end_time_ms: Some(60_000),
                field4: Some(field4),
                mime_type: Some(mime_type.to_string()),
                ..Default::default()
            }
            .encode(),
        )
    }

    fn header_part(header_id: i32, seq: i64, content_length: i64) -> Vec<u8> {
        header_part_full(header_id, seq, Some(0), Some(4_000), content_length)
    }

    fn header_part_full(
        header_id: i32,
        seq: i64,
        start_ms: Option<i32>,
        duration_ms: Option<i32>,
        content_length: i64,
    ) -> Vec<u8> {
        ump_part(
            20,
            &MediaHeader {
                header_id: Some(header_id),
                itag: Some(137),
                format_id: Some(format_id()),
                sequence_number: Some(seq),
                start_ms,
                duration_ms,
                content_length: Some(content_length),
                is_init_seg: Some(false),
                ..Default::default()
            }
            .encode(),
        )
    }

    fn data_part(header_id: i32, data: &[u8]) -> Vec<u8> {
        let mut payload = vec![header_id as u8];
        payload.extend_from_slice(data);
        ump_part(21, &payload)
    }

    fn end_part(header_id: i32) -> Vec<u8> {
        ump_part(22, &[header_id as u8])
    }

    fn full_response(field4: i32, seq: i64) -> Vec<u8> {
        ump_stream(&[
            fim_part(field4, "video/mp4"),
            header_part(1, seq, 6),
            data_part(1, b"hello!"),
            end_part(1),
        ])
    }

    #[derive(Default)]
    struct RecordingCallback {
        errors: Vec<UmpException>,
        redirects: Vec<String>,
        ready: Vec<FormatState>,
        formats_changed: Option<Vec<FormatState>>,
    }

    impl UmpSessionCallback for RecordingCallback {
        fn on_error(&mut self, e: &UmpException) {
            self.errors.push(e.clone());
        }

        fn on_redirect(&mut self, url: &str) {
            self.redirects.push(url.to_string());
        }

        fn on_format_ready(&mut self, format: &FormatState) {
            self.ready.push(format.clone());
        }

        fn on_formats_changed(&mut self, formats: &[FormatState]) {
            self.formats_changed = Some(formats.to_vec());
        }
    }

    fn new_state() -> (UmpSessionState, RecordingCallback) {
        (UmpSessionState::new(), RecordingCallback::default())
    }

    /// Kotlin's `dispatchAll`: parse the stream and dispatch each
    /// part, delivering the returned events to the callback in order.
    fn dispatch_all(
        state: &mut UmpSessionState,
        callback: &mut RecordingCallback,
        bytes: &[u8],
    ) {
        let mut parts: Vec<UmpPart> = Vec::new();
        UmpStreamReader::new(Cursor::new(bytes.to_vec()))
            .read_parts(|part| parts.push(part));
        for part in &parts {
            let events = state.dispatch(part).expect("dispatch should succeed");
            deliver_events(&events, callback);
        }
    }

    fn only_format(state: &UmpSessionState) -> &FormatState {
        assert_eq!(1, state.formats.len());
        &state.formats[0].1
    }

    // -- session state / dispatch ------------------------------------------

    #[test]
    fn dispatch_full_sequence_promotes_and_projects() {
        let (mut state, mut callback) = new_state();
        dispatch_all(&mut state, &mut callback, &full_response(5, 5));
        let format = only_format(&state).clone();
        assert_eq!(1, callback.ready.len());
        // Kotlin asserts identity (assertSame) against the live format;
        // events carry clones here, so compare the identifying fields.
        assert_eq!(format.format_id, callback.ready[0].format_id);
        assert_eq!(format.anchor_seq, callback.ready[0].anchor_seq);
        assert!(callback.formats_changed.is_some());
        // Consumed range = fq1 of the block.
        assert_eq!(
            vec![ConsumedRange {
                start_time_ms: 0,
                duration_ms: 4_000,
                start_seq: 5,
                end_seq: 5,
            }],
            format.consumed_ranges_sorted(),
        );
        // BufferedRange projection.
        let ranges = format.buffered_ranges();
        assert_eq!(1, ranges.len());
        assert_eq!(Some(format_id()), ranges[0].format_id);
        assert_eq!(Some(0), ranges[0].start_time_ms);
        assert_eq!(Some(4_000), ranges[0].duration_ms);
        assert_eq!(Some(5), ranges[0].start_segment_index);
        assert_eq!(Some(5), ranges[0].end_segment_index);
        assert_eq!(
            Some(TimeRange {
                start: Some(0),
                duration: Some(4_000),
                timescale: Some(1000),
                unknown_fields: Vec::new(),
            }),
            ranges[0].time_range,
        );
        // The block stays pending after promotion (original semantics)
        // and is the last sequence.
        assert!(format.has_last_sequence());
        assert_eq!(5, format.anchor_seq);
        assert_eq!(
            b"hello!".as_slice(),
            format.pending_block(1).unwrap().bytes().as_slice()
        );
    }

    #[test]
    fn dispatch_duplicate_seq_header_dropped() {
        let (mut state, mut callback) = new_state();
        dispatch_all(
            &mut state,
            &mut callback,
            &ump_stream(&[
                fim_part(5, "video/mp4"),
                header_part(1, 5, 6),
                header_part(2, 5, 6),
            ]),
        );
        let format = only_format(&state);
        assert_eq!(1, format.pending_sorted().len());
        assert!(format.pending_block(1).is_some());
        assert!(format.pending_block(2).is_none());
    }

    #[test]
    fn dispatch_data_for_unknown_header_dropped() {
        let (mut state, mut callback) = new_state();
        dispatch_all(
            &mut state,
            &mut callback,
            &ump_stream(&[fim_part(5, "video/mp4"), data_part(99, b"hello!")]),
        );
        let format = only_format(&state);
        assert!(format.pending_sorted().is_empty());
        assert!(format.consumed_ranges_sorted().is_empty());
    }

    #[test]
    fn dispatch_sabr_error_throws_and_notifies() {
        let (mut state, mut callback) = new_state();
        let part = UmpPart {
            part_type: 44,
            payload: SabrError {
                r#type: Some("sabr_error_type".to_string()),
                code: Some(7),
                ..Default::default()
            }
            .encode(),
        };
        let thrown = state.dispatch(&part).unwrap_err();
        // Mirror Kotlin: wrap -> onError -> throw.
        let events = vec![SessionEvent::Error(state.wrap(&thrown))];
        deliver_events(&events, &mut callback);
        assert_eq!(-1, thrown.error_code);
        assert_eq!("[7] sabr_error_type", thrown.message);
        assert_eq!(1, callback.errors.len());
        assert_eq!(-1, callback.errors[0].error_code);
    }

    #[test]
    fn dispatch_redirect_stored_and_empty_rejected() {
        let (mut state, mut callback) = new_state();
        let part = UmpPart {
            part_type: 43,
            payload: SabrRedirect {
                url: Some("https://example.test/next".to_string()),
                ..Default::default()
            }
            .encode(),
        };
        let events = state.dispatch(&part).unwrap();
        deliver_events(&events, &mut callback);
        assert_eq!(
            Some("https://example.test/next".to_string()),
            state.redirect_url
        );
        assert_eq!(
            vec!["https://example.test/next".to_string()],
            callback.redirects
        );
        let part = UmpPart {
            part_type: 43,
            payload: SabrRedirect {
                url: Some(String::new()),
                ..Default::default()
            }
            .encode(),
        };
        let thrown = state.dispatch(&part).unwrap_err();
        assert_eq!(-2, thrown.error_code);
        assert_eq!("redirect url is empty", thrown.message);
    }

    #[test]
    fn dispatch_policy_stores_cookie_and_backoff_keeps_previous_when_null() {
        let (mut state, _callback) = new_state();
        state
            .dispatch(&UmpPart {
                part_type: 35,
                payload: NextRequestPolicy {
                    backoff_time_ms: Some(250),
                    playback_cookie: Some(PlaybackCookie {
                        field1: Some(7),
                        ..Default::default()
                    }),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(250, state.backoff_time_ms);
        assert_eq!(Some(7), state.playback_cookie.as_ref().unwrap().field1);
        state
            .dispatch(&UmpPart {
                part_type: 35,
                payload: NextRequestPolicy {
                    playback_cookie: Some(PlaybackCookie {
                        field1: Some(8),
                        ..Default::default()
                    }),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(250, state.backoff_time_ms); // unchanged: new policy carried no backoff
        assert_eq!(Some(8), state.playback_cookie.as_ref().unwrap().field1); // cookie replaced wholesale
    }

    #[test]
    fn dispatch_protection_status_sets_protect_code() {
        let (mut state, _callback) = new_state();
        assert_eq!(-1, state.protect_code);
        state
            .dispatch(&UmpPart {
                part_type: 58,
                payload: StreamProtectionStatus {
                    status: Some(3),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(3, state.protect_code);
    }

    #[test]
    fn dispatch_context_lifecycle_and_projections() {
        let (mut state, _callback) = new_state();
        let value_a: Vec<u8> = vec![1, 2, 3];
        state
            .dispatch(&UmpPart {
                part_type: 57,
                payload: SabrContextUpdate {
                    r#type: Some(3),
                    value: Some(value_a.clone()),
                    send_by_default: Some(true),
                    write_policy: Some(
                        SabrContextUpdateWritePolicy::SabrContextWritePolicyOverwrite,
                    ),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(1, state.sabr_contexts_for_request().len());
        assert_eq!(Some(3), state.sabr_contexts_for_request()[0].r#type);
        assert_eq!(
            Some(value_a.clone()),
            state.sabr_contexts_for_request()[0].value
        );
        assert!(state.unsent_sabr_context_types().is_empty());

        // KEEP_EXISTING must not overwrite.
        state
            .dispatch(&UmpPart {
                part_type: 57,
                payload: SabrContextUpdate {
                    r#type: Some(3),
                    value: Some(vec![9]),
                    send_by_default: Some(true),
                    write_policy: Some(
                        SabrContextUpdateWritePolicy::SabrContextWritePolicyKeepExisting,
                    ),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(Some(value_a), state.contexts.get(&3).unwrap().value);

        // A non-default context is unsent until a sending policy starts it.
        state
            .dispatch(&UmpPart {
                part_type: 57,
                payload: SabrContextUpdate {
                    r#type: Some(4),
                    value: Some(vec![5]),
                    send_by_default: Some(false),
                    write_policy: Some(
                        SabrContextUpdateWritePolicy::SabrContextWritePolicyOverwrite,
                    ),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(vec![4], state.unsent_sabr_context_types());
        state
            .dispatch(&UmpPart {
                part_type: 59,
                payload: SabrContextSendingPolicy {
                    start_policy: vec![4],
                    stop_policy: vec![3],
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert_eq!(HashSet::from([4]), state.active_context_types);
        assert_eq!(vec![3], state.unsent_sabr_context_types());
        // Discard removes the stored context itself.
        state
            .dispatch(&UmpPart {
                part_type: 59,
                payload: SabrContextSendingPolicy {
                    discard_policy: vec![4],
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        assert!(!state.contexts.contains_key(&4));
    }

    #[test]
    fn dispatch_unknown_part_ignored() {
        let (mut state, mut callback) = new_state();
        let events = state
            .dispatch(&UmpPart {
                part_type: 999,
                payload: vec![1, 2, 3],
            })
            .unwrap();
        deliver_events(&events, &mut callback);
        assert!(state.formats.is_empty());
        assert!(callback.errors.is_empty());
    }

    #[test]
    fn reset_semantics_pending_cleared_consumed_survive_full_reset_clears_more() {
        let (mut state, mut callback) = new_state();
        dispatch_all(&mut state, &mut callback, &full_response(5, 5));
        state
            .dispatch(&UmpPart {
                part_type: 57,
                payload: SabrContextUpdate {
                    r#type: Some(3),
                    value: Some(vec![1]),
                    send_by_default: Some(true),
                    write_policy: Some(
                        SabrContextUpdateWritePolicy::SabrContextWritePolicyOverwrite,
                    ),
                    ..Default::default()
                }
                .encode(),
            })
            .unwrap();
        state.reset_for_next_response();
        {
            let format = only_format(&state);
            assert!(format.pending_sorted().is_empty());
            assert_eq!(1, format.consumed_ranges_sorted().len()); // consumed survives
        }
        assert_eq!(1, state.contexts.len()); // contexts survive
        assert_eq!(-1, state.protect_code);
        assert!(state.redirect_url.is_none());
        assert!(state.pending_header.is_empty());

        state.full_reset();
        let format = only_format(&state);
        assert!(format.consumed_ranges_sorted().is_empty());
        assert!(state.contexts.is_empty());
        assert!(state.active_context_types.is_empty());
    }

    #[test]
    fn buffered_range_clamps_huge_sequence_to_int_max() {
        let (mut state, mut callback) = new_state();
        let big_seq: i64 = 3_000_000_000;
        dispatch_all(
            &mut state,
            &mut callback,
            &ump_stream(&[
                fim_part(5, "video/mp4"),
                header_part(1, big_seq, 6),
                data_part(1, b"hello!"),
                end_part(1),
            ]),
        );
        let ranges = only_format(&state).buffered_ranges();
        let range = ranges.first().unwrap();
        assert_eq!(Some(i32::MAX), range.start_segment_index);
        assert_eq!(Some(i32::MAX), range.end_segment_index);
    }

    #[test]
    fn media_header_time_range_derivation() {
        let (mut state, mut callback) = new_state();
        // No start_ms/duration_ms: derived from time_range with
        // integer division first.
        let header = MediaHeader {
            header_id: Some(1),
            itag: Some(137),
            format_id: Some(format_id()),
            sequence_number: Some(5),
            content_length: Some(6),
            time_range: Some(TimeRange {
                start: Some(15_999),
                duration: Some(8_001),
                timescale: Some(1000),
                ..Default::default()
            }),
            ..Default::default()
        };
        dispatch_all(
            &mut state,
            &mut callback,
            &ump_stream(&[fim_part(5, "video/mp4"), ump_part(20, &header.encode())]),
        );
        let block = only_format(&state).pending_block(1).unwrap();
        assert_eq!(15_000, block.start_ms); // (15999 / 1000) * 1000
        assert_eq!(8_000, block.duration_ms);
    }

    // -- MediaBlockReader (ho6) ---------------------------------------------

    fn reader_block() -> MediaBlock {
        let mut block = MediaBlock::new(
            1,
            137,
            Some(format_id()),
            0,
            4_000,
            5,
            0,
            10,
            false,
            None,
        );
        block.append(b"abc");
        block.append(b"def");
        block
    }

    #[test]
    fn media_block_reader_honours_content_length_and_crosses_chunks() {
        let mut reader = MediaBlockReader::new(reader_block());
        assert_eq!(10, reader.remaining()); // header-authoritative, not the buffered 6
        let mut dst = [0u8; 4];
        assert_eq!(4, reader.read_into(&mut dst));
        assert_eq!(b"abcd".as_slice(), &dst[..]);
        assert_eq!(6, reader.remaining());
        assert_eq!(2, reader.read_into(&mut dst));
        assert_eq!(b"ef".as_slice(), &dst[..2]);
        assert_eq!(-1, reader.read_into(&mut dst)); // buffered bytes exhausted
        assert_eq!(-1, reader.read_into(&mut []));
    }

    #[test]
    fn media_block_reader_skip() {
        let mut reader = MediaBlockReader::new(reader_block());
        assert_eq!(4, reader.skip(4));
        assert_eq!(6, reader.remaining());
        assert_eq!(2, reader.skip(100)); // only buffered bytes can be skipped
        assert_eq!(0, reader.skip(0));
    }
}
