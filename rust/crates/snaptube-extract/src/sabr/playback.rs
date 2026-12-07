//! SABR playback data source (port of the Kotlin
//! `SabrPlaybackDataSource.kt`, Wave K4c; EXTRACTOR-RE.md sections
//! 5.3, 7.4 and 7.5).
//!
//! The original implements the plugin's own byte-serialised
//! data-source interface (not ExoPlayer's DataSource) with the shape
//! `open` / `read` / `getPosition` / `getContentLength` / `close`,
//! plus the desktop-only `downloadTo` convenience. This port keeps
//! that shape as plain methods.
//!
//! Async -> sync adaptation (the one deliberate shape change): in
//! Kotlin the `UmpRequestHelper` session runs as a coroutine in a
//! supplied scope and its listener callbacks feed an
//! `ArrayBlockingQueue(10)` that `read` polls with a timeout. Here
//! the helper is owned by a dedicated `std::thread` and the listener
//! is a small producer struct feeding a bounded blocking queue built
//! on `Mutex` + `Condvar` (capacity 10, blocking `put`, timed
//! `poll`), so every observable semantic — back-pressure, dedup of
//! resent sequences, timeout, terminal-error delivery — is preserved
//! without a coroutine runtime. The Kotlin `scope` constructor
//! parameter therefore has no counterpart; the session thread is
//! spawned by [`SabrPlaybackDataSource::open`].
//!
//! Cancellation: Kotlin `close()` sets `closed` and calls
//! `helper.cancel()`. Here `close()` sets the shared closed flag
//! (the producer drops everything from that point, exactly as the
//! Kotlin listener does), clears the queue and offers an end item so
//! a blocked reader wakes to -1; the helper's own `cancel()` is
//! invoked from a short-lived canceller thread, because the session
//! thread holds the helper for the whole `run()` and `close()` must
//! never block on an in-flight transport call.

use std::collections::{HashSet, VecDeque};
use std::fmt;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use super::descriptor::SabrUrl;
use super::request::{
    SabrPoTokenCallback, SabrTransport, ThreadSleeper, UmpRequestHelper, UmpRequestListener,
};
use super::state::{FormatState, MediaBlock, MediaBlockReader, UmpException};
use super::wire::{DataSourceInfo, FormatId, StreamInfo, StreamType};
use crate::codec_table;
use crate::model::MediaKind;

// ---------------------------------------------------------------------
// ErrorInfo / SabrPlaybackTerminalException (the nested `c` and the
// terminal exception of the Kotlin data source)
// ---------------------------------------------------------------------

/// Port of the nested `SabrPlaybackDataSource.c` (ErrorInfo).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ErrorInfo {
    pub original_error_code: Option<String>,
    pub request_round: Option<i32>,
    pub protect_code: Option<i32>,
    pub wait_time_ms: Option<i64>,
}

/// Port of the nested `SabrPlaybackTerminalException`: the terminal
/// error of a SABR session, rethrown as-is by
/// [`SabrPlaybackDataSource::read`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SabrPlaybackTerminalException {
    pub error_code: String,
    pub error_message: Option<String>,
    pub error_info: Option<ErrorInfo>,
}

impl SabrPlaybackTerminalException {
    /// A plain I/O-style failure of the data source itself (the
    /// Kotlin `IOException(message)` throws in `read` / `applySeek`):
    /// no SABR error code and no diagnostics are attached.
    fn io(message: String) -> Self {
        Self {
            error_code: String::new(),
            error_message: Some(message),
            error_info: None,
        }
    }
}

impl fmt::Display for SabrPlaybackTerminalException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.error_message {
            Some(message) => f.write_str(message),
            None => f.write_str(&self.error_code),
        }
    }
}

impl std::error::Error for SabrPlaybackTerminalException {}

/// Port of `SabrPlaybackDataSource.d(UmpException)`
/// (`UmpException.toSabrTerminalException`): convert a helper error
/// into the terminal exception, extracting requestRound /
/// protectCode / waitTimeMs diagnostics out of the message with the
/// original's three static regexes.
pub fn ump_to_terminal(e: &UmpException) -> SabrPlaybackTerminalException {
    fn request_round_regex() -> &'static regex::Regex {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"requestRound=(\d+)").expect("static regex"))
    }
    fn protect_code_regex() -> &'static regex::Regex {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"protectCode\s*=\s*(\d+)").expect("static regex"))
    }
    fn wait_time_regex() -> &'static regex::Regex {
        static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
        RE.get_or_init(|| regex::Regex::new(r"waitTime=(\d+)ms").expect("static regex"))
    }
    let message = &e.message;
    let info = ErrorInfo {
        original_error_code: Some(e.error_code.to_string()),
        request_round: request_round_regex()
            .captures(message)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok()),
        protect_code: protect_code_regex()
            .captures(message)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i32>().ok()),
        wait_time_ms: wait_time_regex()
            .captures(message)
            .and_then(|c| c.get(1))
            .and_then(|m| m.as_str().parse::<i64>().ok()),
    };
    SabrPlaybackTerminalException {
        error_code: e.error_code.to_string(),
        error_message: Some(if message.is_empty() {
            "SABR playback terminal error".to_string()
        } else {
            message.clone()
        }),
        error_info: Some(info),
    }
}

// ---------------------------------------------------------------------
// The bounded blocking queue (the original's ArrayBlockingQueue(10))
// ---------------------------------------------------------------------

/// One queue slot (the original's nested `DataBlock(data, isEnd,
/// exception)`).
enum DataQueueItem {
    Block(MediaBlock),
    Error(SabrPlaybackTerminalException),
    End,
}

/// A capacity-10 blocking queue on `Mutex` + `Condvar`: `put` blocks
/// while full (back-pressuring the producer, as the original's
/// blocking `put` back-pressures its request thread) but abandons the
/// put once the session is closed; `poll` waits up to a timeout.
struct BlockingQueue {
    items: Mutex<VecDeque<DataQueueItem>>,
    not_empty: Condvar,
    not_full: Condvar,
}

const QUEUE_CAPACITY: usize = 10;

impl BlockingQueue {
    fn new() -> Self {
        Self {
            items: Mutex::new(VecDeque::new()),
            not_empty: Condvar::new(),
            not_full: Condvar::new(),
        }
    }

    /// Blocking put; returns false when the session was closed while
    /// waiting (the Kotlin put's InterruptedException path).
    fn put(&self, item: DataQueueItem, closed: &AtomicBool) -> bool {
        let mut items = self.items.lock().expect("queue mutex");
        loop {
            if closed.load(Ordering::SeqCst) {
                return false;
            }
            if items.len() < QUEUE_CAPACITY {
                items.push_back(item);
                self.not_empty.notify_one();
                return true;
            }
            let (guard, _) = self
                .not_full
                .wait_timeout(items, Duration::from_millis(50))
                .expect("queue mutex");
            items = guard;
        }
    }

    /// Timed poll (the Kotlin `queue.poll(readTimeoutMs, MILLISECONDS)`).
    fn poll(&self, timeout: Duration) -> Option<DataQueueItem> {
        let deadline = Instant::now() + timeout;
        let mut items = self.items.lock().expect("queue mutex");
        loop {
            if let Some(item) = items.pop_front() {
                self.not_full.notify_one();
                return Some(item);
            }
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return None;
            }
            let (guard, _) = self
                .not_empty
                .wait_timeout(items, remaining)
                .expect("queue mutex");
            items = guard;
        }
    }

    fn clear(&self) {
        let mut items = self.items.lock().expect("queue mutex");
        items.clear();
        self.not_full.notify_all();
    }

    /// `queue.offer(End)` in close(): never blocks; if the queue is
    /// somehow full the end item replaces the tail (close() clears
    /// first, so this is only a belt-and-braces path).
    fn offer_end(&self) {
        let mut items = self.items.lock().expect("queue mutex");
        if items.len() >= QUEUE_CAPACITY {
            items.pop_back();
        }
        items.push_back(DataQueueItem::End);
        self.not_empty.notify_one();
    }
}

/// State shared between the data source (consumer side) and the
/// queue producer (listener side) of one open() session.
struct SessionShared {
    queue: BlockingQueue,
    seen_sequences: Mutex<HashSet<i64>>,
    closed: AtomicBool,
    selected_itag: AtomicI32,
}

impl SessionShared {
    fn new(selected_itag: i32) -> Self {
        Self {
            queue: BlockingQueue::new(),
            seen_sequences: Mutex::new(HashSet::new()),
            closed: AtomicBool::new(false),
            selected_itag: AtomicI32::new(selected_itag),
        }
    }
}

/// The producer side (the Kotlin data source's own
/// `UmpRequestListener` implementation, split out because in Rust
/// the helper owns its listener while the data source owns the
/// helper's thread).
struct QueueProducer {
    shared: Arc<SessionShared>,
}

impl UmpRequestListener for QueueProducer {
    /// Port of `b(b75)`: drop when closed or the format's itag is not
    /// the selected one; else enqueue each pending block (sorted by
    /// sequence) whose sequence number is not in the seen set, adding
    /// it to the set as it is enqueued.
    fn on_format_ready(&mut self, state: &FormatState) {
        if self.shared.closed.load(Ordering::SeqCst) {
            return;
        }
        let itag = match state.format_id.as_ref().and_then(|f| f.itag) {
            Some(itag) => itag,
            None => return,
        };
        if itag != self.shared.selected_itag.load(Ordering::SeqCst) {
            return;
        }
        for block in state.pending_sorted() {
            let sequence = block.sequence_number;
            {
                let seen = self.shared.seen_sequences.lock().expect("seen mutex");
                if seen.contains(&sequence) {
                    continue;
                }
            }
            if self
                .shared
                .queue
                .put(DataQueueItem::Block(block.clone()), &self.shared.closed)
            {
                self.shared
                    .seen_sequences
                    .lock()
                    .expect("seen mutex")
                    .insert(sequence);
            } else {
                return;
            }
        }
    }

    /// Port of `a(UmpException)`: convert to the terminal exception
    /// and enqueue it as an error item. (The Rust listener trait only
    /// ever delivers normalised `UmpException`s, so the Kotlin
    /// defensive non-UmpException branch has no counterpart.)
    fn on_error(&mut self, e: &UmpException) {
        if self.shared.closed.load(Ordering::SeqCst) {
            return;
        }
        self.shared.queue.put(
            DataQueueItem::Error(ump_to_terminal(e)),
            &self.shared.closed,
        );
    }

    /// Port of `onFinish()`: enqueue an end item.
    fn on_finish(&mut self) {
        if self.shared.closed.load(Ordering::SeqCst) {
            return;
        }
        self.shared
            .queue
            .put(DataQueueItem::End, &self.shared.closed);
    }
}

/// Invoke `cancel()` on a helper owned by its session thread. The
/// session thread holds the helper lock for the whole `run()`, so
/// this runs on a detached canceller thread: `close()` / `reset()`
/// return immediately, and the cancel lands as soon as the session
/// thread releases the helper (the shared closed flag has already
/// stopped all observable output by then).
fn spawn_canceller(helper: &Arc<Mutex<UmpRequestHelper>>) {
    let helper = Arc::clone(helper);
    std::thread::spawn(move || {
        if let Ok(mut guard) = helper.lock() {
            guard.cancel();
        }
    });
}

// ---------------------------------------------------------------------
// The data source
// ---------------------------------------------------------------------

/// The SABR playback data source. See the module docs for the
/// threading model. `read_timeout_ms` defaults in Kotlin to the
/// original's hard-coded 20_000 ms queue poll timeout.
pub struct SabrPlaybackDataSource {
    transport: Arc<dyn SabrTransport>,
    po_token_callback: Option<Arc<dyn SabrPoTokenCallback>>,
    read_timeout_ms: i64,
    // Session state (original field letters noted per member in the
    // Kotlin source: helper a, queue b, current block c, position d,
    // reader e, selected itag f, seen sequences g, closed h,
    // pending seek i).
    helper: Option<Arc<Mutex<UmpRequestHelper>>>,
    shared: Option<Arc<SessionShared>>,
    current_block: Option<MediaBlock>,
    position_in_block: i64,
    reader: Option<MediaBlockReader>,
    closed: bool,
    pending_seek: i64,
}

impl SabrPlaybackDataSource {
    /// Mirror of the Kotlin constructor, minus the coroutine `scope`
    /// (the session thread is spawned by `open`; see module docs).
    pub fn new(
        transport: Arc<dyn SabrTransport>,
        po_token_callback: Option<Arc<dyn SabrPoTokenCallback>>,
        read_timeout_ms: i64,
    ) -> Self {
        Self {
            transport,
            po_token_callback,
            read_timeout_ms,
            helper: None,
            shared: None,
            current_block: None,
            position_in_block: 0,
            reader: None,
            closed: false,
            pending_seek: 0,
        }
    }

    /// Port of `u(DataParams)`: full reset, parse the SABR URL, gate
    /// the itag on the codec table, build the selected format's
    /// `FormatId` (audio slot iff the codec is audio, else the video
    /// slot — the other slot stays null), construct and launch the
    /// request helper, and return the stream infos.
    ///
    /// Errors carry the original's exact messages: `parse SabrParams
    /// fail, ...` for a bad descriptor, or `unSupported <itag>` for
    /// an itag the codec table does not know.
    pub fn open(
        &mut self,
        url: &str,
        start_position: i64,
        start_time_ms: i64,
    ) -> Result<DataSourceInfo, SabrPlaybackTerminalException> {
        self.reset();
        self.pending_seek = start_position;
        let sabr_url = SabrUrl::new(url).map_err(SabrPlaybackTerminalException::io)?;
        let itag = sabr_url.itag();
        let codec = codec_table::for_itag(itag)
            .ok_or_else(|| SabrPlaybackTerminalException::io(format!("unSupported {itag}")))?;
        let is_audio = codec.kind == MediaKind::Audio;

        // e(esb, isAudio): the single selected FormatId, placed in the
        // audio slot iff the codec is audio, else the video slot.
        let selected_format_id = FormatId {
            itag: Some(itag),
            last_modified: Some(sabr_url.last_modified()),
            xtags: sabr_url.xtags().map(str::to_owned),
            unknown_fields: Vec::new(),
        };
        let video_format_id = if is_audio {
            None
        } else {
            Some(selected_format_id.clone())
        };
        let audio_format_id = if is_audio {
            Some(selected_format_id)
        } else {
            None
        };

        let shared = Arc::new(SessionShared::new(itag));
        self.shared = Some(Arc::clone(&shared));

        // l(esb, videoFmt, audioFmt, startTimeMs): the helper's
        // initial GVS PO token is the URL's pot= parameter (section
        // 7.5), and its sleeper is the real (thread) sleeper — the
        // Kotlin default.
        let mut helper = UmpRequestHelper::new(
            sabr_url.base_url(),
            sabr_url.play_config().to_owned(),
            video_format_id,
            audio_format_id,
            sabr_url.video_id().unwrap_or_default().to_owned(),
            Arc::clone(&self.transport),
            self.po_token_callback.clone(),
            Arc::new(ThreadSleeper),
            720,
            sabr_url.po_token().unwrap_or_default(),
        );
        helper.listener = Some(Box::new(QueueProducer { shared }));
        helper.set_start_time_ms(start_time_ms);
        let helper = Arc::new(Mutex::new(helper));
        self.helper = Some(Arc::clone(&helper));
        std::thread::spawn(move || {
            // run() has already delivered its terminal outcome to the
            // listener (on_error / on_finish) before returning an
            // error; the return value is the thread-caller signal,
            // which the data source has consumed through the queue.
            // Swallow it here so the thread ends quietly.
            let result = {
                let mut guard = helper.lock().expect("helper mutex");
                guard.run()
            };
            let _ = result;
        });
        Ok(self.data_source_info(&sabr_url))
    }

    /// Port of `c(boolean)`: the DataSourceInfo for an open() call.
    /// The stream types come from the URL (the descriptor's selected
    /// format): audio alone for an audio format, else video + audio.
    fn data_source_info(&self, sabr_url: &SabrUrl) -> DataSourceInfo {
        let stream_infos = sabr_url
            .stream_types()
            .iter()
            .map(|stream_type| StreamInfo {
                stream_id: Some(
                    if *stream_type == StreamType::Video {
                        "video"
                    } else {
                        "audio"
                    }
                    .to_string(),
                ),
                stream_type: Some(*stream_type),
                ..Default::default()
            })
            .collect();
        DataSourceInfo {
            stream_infos,
            content_length: Some(0),
            ..Default::default()
        }
    }

    /// Port of `read(byte[], int, int)`, section 5.3 exact (the Rust
    /// buffer slice replaces the Kotlin buffer + offset + length
    /// triple): an empty buffer returns 0; closed returns -1; with no
    /// current block the queue is polled for `read_timeout_ms` — a
    /// timeout throws `UMP data read timeout`, an error item rethrows
    /// its terminal exception as-is, an end item returns -1.
    /// Otherwise the pending seek is applied (see the seek block
    /// below) and `min(remaining, len)` bytes are copied.
    ///
    /// Faithful quirk, as decompiled: the copy's own return value is
    /// ignored and the requested minimum is returned and counted, and
    /// a block whose reader has no remaining bytes is cleared and 0
    /// is returned (the next read polls the queue again).
    pub fn read(&mut self, buf: &mut [u8]) -> Result<i32, SabrPlaybackTerminalException> {
        if buf.is_empty() {
            return Ok(0);
        }
        if self.closed {
            return Ok(-1);
        }
        if self.current_block.is_none() {
            let shared = match &self.shared {
                Some(shared) => Arc::clone(shared),
                None => return Ok(-1),
            };
            let item = shared
                .queue
                .poll(Duration::from_millis(self.read_timeout_ms.max(0) as u64))
                .ok_or_else(|| {
                    SabrPlaybackTerminalException::io("UMP data read timeout".to_string())
                })?;
            match item {
                DataQueueItem::Error(error) => return Err(error),
                DataQueueItem::End => return Ok(-1),
                DataQueueItem::Block(block) => {
                    self.reader = Some(MediaBlockReader::new(block.clone()));
                    self.current_block = Some(block);
                    self.position_in_block = 0;
                }
            }
        }
        let mut result: Option<i32> = None;
        let mut clear = false;
        if let Some(reader) = &mut self.reader {
            if reader.remaining() > 0 {
                // Port of `q(ho6)`: apply the pending seek against the
                // current block. With block start `g` and content
                // length `h`: a seek before `g` throws; a seek inside
                // the block skips `seek - g`; a seek at or past the
                // block end keeps the skip amount at `h` — the whole
                // block is skipped (the original's fall-through,
                // quoted in section 7.4). The pending seek is zeroed
                // after applying.
                let seek = self.pending_seek;
                if seek > 0 {
                    if let Some(block) = &self.current_block {
                        let start = block.start_data_range;
                        let mut skip = block.content_length;
                        if seek < start + block.content_length {
                            if seek < start {
                                return Err(SabrPlaybackTerminalException::io(format!(
                                    "Seek position {seek} is before block start {start}"
                                )));
                            }
                            skip = seek - start;
                        }
                        reader.skip(skip);
                        self.pending_seek = 0;
                    }
                }
                let count = reader.remaining().min(buf.len() as i64);
                // The copy's own return value is ignored, as in the
                // original (see the doc comment above).
                let _ = reader.read_into(&mut buf[..count as usize]);
                self.position_in_block += count;
                if reader.remaining() <= 0 {
                    clear = true;
                }
                result = Some(count as i32);
            } else {
                clear = true;
            }
        }
        if clear {
            self.clear_current_block();
        }
        Ok(result.unwrap_or(0))
    }

    /// Port of `m()`: drop the current block and its reader.
    fn clear_current_block(&mut self) {
        self.reader = None;
        self.current_block = None;
    }

    /// Port of `getPosition()`: bytes read in the current block.
    pub fn get_position(&self) -> i64 {
        self.position_in_block
    }

    /// Port of `getContentLength()`: always 0.
    pub fn get_content_length(&self) -> i64 {
        0
    }

    /// Port of `close()`: set closed, cancel the session, clear the
    /// queue, offer an end item (so a blocked reader wakes to -1),
    /// and zero the counters; the pending seek is zeroed in the
    /// original's finally block. Idempotent, as in the original.
    pub fn close(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        if let Some(shared) = &self.shared {
            shared.closed.store(true, Ordering::SeqCst);
        }
        if let Some(helper) = self.helper.take() {
            spawn_canceller(&helper);
        }
        if let Some(shared) = &self.shared {
            shared.queue.clear();
        }
        self.current_block = None;
        self.reader = None;
        self.position_in_block = 0;
        if let Some(shared) = &self.shared {
            shared.queue.offer_end();
        }
        self.pending_seek = 0;
    }

    /// Port of `p()`: the full reset performed by open().
    fn reset(&mut self) {
        if let Some(shared) = &self.shared {
            shared.closed.store(true, Ordering::SeqCst);
        }
        if let Some(helper) = self.helper.take() {
            spawn_canceller(&helper);
        }
        if let Some(shared) = self.shared.take() {
            shared.queue.clear();
        }
        self.current_block = None;
        self.reader = None;
        self.position_in_block = 0;
        self.closed = false;
    }

    /// Desktop convenience (no original counterpart): drain the data
    /// source into the file at `output` with a 64 KiB buffer,
    /// reporting cumulative bytes to `on_progress`, and close in a
    /// finally block. The caller must have opened the source first.
    /// (Kotlin runs this on Dispatchers.IO because read blocks; here
    /// read is already a blocking call on the caller's thread.)
    pub fn download_to(
        &mut self,
        output: &Path,
        on_progress: &mut dyn FnMut(i64),
    ) -> Result<(), SabrPlaybackTerminalException> {
        let result = (|| {
            let mut out = File::create(output)
                .map_err(|e| SabrPlaybackTerminalException::io(e.to_string()))?;
            let mut buffer = vec![0u8; 64 * 1024];
            let mut total: i64 = 0;
            loop {
                let count = self.read(&mut buffer)?;
                if count == -1 {
                    break;
                }
                if count == 0 {
                    continue;
                }
                out.write_all(&buffer[..count as usize])
                    .map_err(|e| SabrPlaybackTerminalException::io(e.to_string()))?;
                total += count as i64;
                on_progress(total);
            }
            Ok(())
        })();
        self.close();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sabr::descriptor::SabrDescriptor;
    use crate::sabr::wire::ump_varint;
    use crate::sabr::wire::{
        FormatInitializationMetadata, MediaHeader, SabrError, StreamProtectionStatus,
    };
    use std::collections::VecDeque;
    use std::io::{Cursor, Read};

    // -- UMP fixtures (mirrors of the Kotlin part builders) -----------

    fn ump_part(part_type: i32, payload: &[u8]) -> Vec<u8> {
        let mut out = ump_varint::encode(part_type).expect("type varint");
        out.extend_from_slice(&ump_varint::encode(payload.len() as i32).expect("len varint"));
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

    fn format_id(itag: i32, last_modified: i64) -> FormatId {
        FormatId {
            itag: Some(itag),
            last_modified: Some(last_modified),
            xtags: None,
            unknown_fields: Vec::new(),
        }
    }

    fn video_format_id() -> FormatId {
        format_id(137, 12345)
    }

    fn audio_format_id() -> FormatId {
        format_id(140, 222)
    }

    fn fim_part(format_id: &FormatId, field4: i32, mime_type: &str) -> Vec<u8> {
        ump_part(
            42,
            &FormatInitializationMetadata {
                video_id: Some("vid1".to_string()),
                format_id: Some(format_id.clone()),
                end_time_ms: Some(60_000),
                field4: Some(field4),
                mime_type: Some(mime_type.to_string()),
                ..Default::default()
            }
            .encode(),
        )
    }

    fn header_part(
        format_id: &FormatId,
        header_id: i32,
        seq: i64,
        content_length: i64,
        start_data_range: i64,
    ) -> Vec<u8> {
        ump_part(
            20,
            &MediaHeader {
                header_id: Some(header_id),
                itag: format_id.itag,
                format_id: Some(format_id.clone()),
                sequence_number: Some(seq),
                start_ms: Some(0),
                duration_ms: Some(4_000),
                start_data_range: Some(start_data_range),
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

    /// FIM(field4 = last seq) + two blocks "hello " (seq 1) and "world" (seq 2).
    fn two_block_response() -> Vec<u8> {
        let video = video_format_id();
        ump_stream(&[
            fim_part(&video, 2, "video/mp4"),
            header_part(&video, 1, 1, 6, 0),
            data_part(1, b"hello "),
            end_part(1),
            header_part(&video, 2, 2, 5, 0),
            data_part(2, b"world"),
            end_part(2),
        ])
    }

    // -- fakes (mirrors of the Kotlin ScriptTransport / FixedTokenCallback)

    type Handler = Box<dyn FnOnce() -> Box<dyn Read + Send> + Send>;

    #[derive(Default)]
    struct ScriptTransport {
        handlers: Mutex<VecDeque<Handler>>,
        urls: Mutex<Vec<String>>,
    }

    impl ScriptTransport {
        fn add(&self, response: Vec<u8>) {
            self.handlers
                .lock()
                .expect("handlers")
                .push_back(Box::new(move || {
                    Box::new(Cursor::new(response)) as Box<dyn Read + Send>
                }));
        }
    }

    impl SabrTransport for ScriptTransport {
        fn post(
            &self,
            url: &str,
            _headers: &[(String, String)],
            _body: &[u8],
        ) -> Result<Box<dyn Read + Send>, UmpException> {
            self.urls.lock().expect("urls").push(url.to_string());
            let handler = self
                .handlers
                .lock()
                .expect("handlers")
                .pop_front()
                .expect("script transport ran out of handlers");
            Ok(handler())
        }
    }

    struct FixedTokenCallback {
        result: Option<String>,
    }

    impl SabrPoTokenCallback for FixedTokenCallback {
        fn refresh_po_token(&self, _bypass_cache: bool) -> Option<String> {
            self.result.clone()
        }
    }

    struct HangingTransport;

    impl SabrTransport for HangingTransport {
        fn post(
            &self,
            _url: &str,
            _headers: &[(String, String)],
            _body: &[u8],
        ) -> Result<Box<dyn Read + Send>, UmpException> {
            // The Kotlin fake awaits cancellation forever; the sync
            // mirror blocks the session thread forever (detached).
            loop {
                std::thread::sleep(Duration::from_secs(60));
            }
        }
    }

    // -- descriptor fixtures ------------------------------------------

    fn sabr_url_for(descriptor: &SabrDescriptor, pot: Option<&str>) -> String {
        let base = SabrUrl::build_sabr_url(
            "https://example.test/videoplayback?expire=1&itag=0",
            descriptor,
        );
        match pot {
            Some(pot) => format!("{base}&pot={pot}"),
            None => base,
        }
    }

    fn video_descriptor() -> SabrDescriptor {
        SabrDescriptor {
            itag: "137".to_string(),
            last_modified: "12345".to_string(),
            play_config: "AQID".to_string(),
            video_id: Some("vid1".to_string()),
            ..Default::default()
        }
    }

    fn audio_descriptor() -> SabrDescriptor {
        SabrDescriptor {
            itag: "140".to_string(),
            last_modified: "222".to_string(),
            play_config: "AQID".to_string(),
            video_id: Some("vid1".to_string()),
            ..Default::default()
        }
    }

    fn temp_path(tag: &str) -> std::path::PathBuf {
        let mut path = std::env::temp_dir();
        path.push(format!("sabr-playback-{tag}-{}.bin", std::process::id()));
        path
    }

    // -- data source end-to-end ----------------------------------------

    #[test]
    fn data_source_video_open_read_and_positions() {
        let transport = Arc::new(ScriptTransport::default());
        transport.add(two_block_response());
        let mut data_source = SabrPlaybackDataSource::new(transport.clone(), None, 20_000);
        let info = data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        assert_eq!(2, info.stream_infos.len());
        assert_eq!(Some("video".to_string()), info.stream_infos[0].stream_id);
        assert_eq!(Some(StreamType::Video), info.stream_infos[0].stream_type);
        assert_eq!(Some("audio".to_string()), info.stream_infos[1].stream_id);
        assert_eq!(Some(StreamType::Audio), info.stream_infos[1].stream_type);
        assert_eq!(Some(0), info.content_length);
        assert_eq!(0, data_source.get_content_length());

        let mut buffer = [0u8; 4];
        assert_eq!(4, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b"hell".as_slice(), buffer.as_slice());
        assert_eq!(4, data_source.get_position());
        assert_eq!(2, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b"o ".as_slice(), &buffer[..2]);
        assert_eq!(6, data_source.get_position());
        assert_eq!(4, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b"worl".as_slice(), buffer.as_slice());
        assert_eq!(4, data_source.get_position());
        assert_eq!(1, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b'd', buffer[0]);
        assert_eq!(-1, data_source.read(&mut buffer).expect("read"));
        assert_eq!(0, data_source.read(&mut []).expect("read"));
        // The helper posted exactly once, to the descriptor's base
        // URL (+ cver/rn). Asserted after the reads: the session runs
        // asynchronously (on its thread), so the URL list is only
        // settled once the stream is consumed.
        let urls = transport.urls.lock().expect("urls");
        assert_eq!(1, urls.len());
        assert!(
            urls[0].starts_with("https://example.test/videoplayback?expire=1&itag=0&cver="),
            "unexpected url: {}",
            urls[0]
        );
        drop(urls);
        data_source.close();
        assert_eq!(-1, data_source.read(&mut buffer).expect("read"));
    }

    #[test]
    fn data_source_audio_open_has_audio_only_stream_info() {
        let transport = Arc::new(ScriptTransport::default());
        let audio = audio_format_id();
        transport.add(ump_stream(&[
            fim_part(&audio, 1, "audio/mp4"),
            header_part(&audio, 1, 1, 3, 0),
            data_part(1, b"abc"),
            end_part(1),
        ]));
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        let info = data_source
            .open(&sabr_url_for(&audio_descriptor(), None), 0, 0)
            .expect("open");
        assert_eq!(1, info.stream_infos.len());
        assert_eq!(Some("audio".to_string()), info.stream_infos[0].stream_id);
        assert_eq!(Some(StreamType::Audio), info.stream_infos[0].stream_type);
        let mut buffer = [0u8; 8];
        assert_eq!(3, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b"abc".as_slice(), &buffer[..3]);
        assert_eq!(-1, data_source.read(&mut buffer).expect("read"));
    }

    #[test]
    fn data_source_download_to_writes_exact_bytes() {
        let transport = Arc::new(ScriptTransport::default());
        transport.add(two_block_response());
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        let file = temp_path("download");
        let mut progress: Vec<i64> = Vec::new();
        data_source
            .download_to(&file, &mut |total| progress.push(total))
            .expect("download_to");
        assert_eq!(
            b"hello world".to_vec(),
            std::fs::read(&file).expect("read file")
        );
        assert_eq!(Some(&11), progress.last());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn data_source_deduplicates_resent_sequences_across_rounds() {
        let transport = Arc::new(ScriptTransport::default());
        let video = video_format_id();
        // Round 1: only seq 1 (field4 = 2, so the session continues).
        transport.add(ump_stream(&[
            fim_part(&video, 2, "video/mp4"),
            header_part(&video, 1, 1, 6, 0),
            data_part(1, b"hello "),
            end_part(1),
        ]));
        // Round 2: seq 1 resent, then seq 2 — the seen set must drop the resend.
        transport.add(ump_stream(&[
            header_part(&video, 1, 1, 6, 0),
            data_part(1, b"hello "),
            end_part(1),
            header_part(&video, 2, 2, 5, 0),
            data_part(2, b"world"),
            end_part(2),
        ]));
        let mut data_source = SabrPlaybackDataSource::new(transport.clone(), None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        let file = temp_path("dedup");
        data_source
            .download_to(&file, &mut |_| {})
            .expect("download_to");
        assert_eq!(
            b"hello world".to_vec(),
            std::fs::read(&file).expect("read file")
        );
        assert_eq!(2, transport.urls.lock().expect("urls").len());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn data_source_unsupported_itag_throws_original_message() {
        let transport = Arc::new(ScriptTransport::default());
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        let descriptor = SabrDescriptor {
            itag: "99999".to_string(),
            last_modified: "1".to_string(),
            play_config: "AQID".to_string(),
            ..Default::default()
        };
        let failure = data_source
            .open(&sabr_url_for(&descriptor, None), 0, 0)
            .expect_err("open must fail");
        assert_eq!(Some("unSupported 99999".to_string()), failure.error_message);
    }

    // -- data source errors ----------------------------------------------

    #[test]
    fn data_source_sabr_error_part_becomes_terminal_exception() {
        let transport = Arc::new(ScriptTransport::default());
        // The helper's outer transport retry consumes the error response 3 times.
        for _ in 0..3 {
            transport.add(ump_stream(&[ump_part(
                44,
                &SabrError {
                    r#type: Some("sabr_error_type".to_string()),
                    code: Some(7),
                    unknown_fields: Vec::new(),
                }
                .encode(),
            )]));
        }
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        let failure = data_source.read(&mut [0u8; 4]).expect_err("read must fail");
        assert_eq!("-1", failure.error_code);
        assert_eq!(
            Some("[7] sabr_error_type".to_string()),
            failure.error_message
        );
        assert_eq!(
            Some("-1".to_string()),
            failure.error_info.expect("error info").original_error_code
        );
    }

    #[test]
    fn data_source_protect_ladder_parses_error_info_fields() {
        let transport = Arc::new(ScriptTransport::default());
        // Six empty protect-3 responses with a working token callback run
        // the helper into its -11 SPS cap, whose message carries all three
        // diagnostics the terminal conversion extracts.
        for _ in 0..6 {
            transport.add(ump_stream(&[ump_part(
                58,
                &StreamProtectionStatus {
                    status: Some(3),
                    ..Default::default()
                }
                .encode(),
            )]));
        }
        let callback = Arc::new(FixedTokenCallback {
            result: Some("dG9rZW4".to_string()),
        });
        let mut data_source = SabrPlaybackDataSource::new(transport, Some(callback), 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        let failure = data_source.read(&mut [0u8; 4]).expect_err("read must fail");
        assert_eq!("-11", failure.error_code);
        let info = failure.error_info.expect("error info");
        assert_eq!(Some("-11".to_string()), info.original_error_code);
        assert_eq!(Some(1), info.request_round);
        assert_eq!(Some(3), info.protect_code);
        assert_eq!(Some(0), info.wait_time_ms);
    }

    #[test]
    fn terminal_conversion_extracts_diagnostics_directly() {
        let converted = ump_to_terminal(&UmpException {
            error_code: -10,
            message: "Response empty，protectCode=3，poTokenLength=0，waitTime=250ms，retryCount=1"
                .to_string(),
        });
        assert_eq!("-10", converted.error_code);
        let info = converted.error_info.as_ref().expect("error info");
        assert_eq!(Some(3), info.protect_code);
        assert_eq!(Some(250), info.wait_time_ms);
        assert_eq!(None, info.request_round);

        let converted11 = ump_to_terminal(&UmpException {
            error_code: -11,
            message: "protectCode = 2，requestRound=4/10，spsRetryCount=5/5，waitTime=500ms，poTokenLength=3"
                .to_string(),
        });
        let info = converted11.error_info.as_ref().expect("error info");
        assert_eq!(Some(4), info.request_round);
        assert_eq!(Some(2), info.protect_code);
        assert_eq!(Some(500), info.wait_time_ms);
    }

    // -- data source seek / timeout ---------------------------------------

    #[test]
    fn data_source_seek_inside_block_starts_at_offset() {
        let transport = Arc::new(ScriptTransport::default());
        let video = video_format_id();
        transport.add(ump_stream(&[
            fim_part(&video, 1, "video/mp4"),
            header_part(&video, 1, 1, 10, 0),
            data_part(1, b"0123456789"),
            end_part(1),
        ]));
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 3, 0)
            .expect("open");
        let mut buffer = [0u8; 4];
        assert_eq!(4, data_source.read(&mut buffer).expect("read"));
        assert_eq!(b"3456".as_slice(), buffer.as_slice());
    }

    #[test]
    fn data_source_seek_before_block_start_throws_exact_message() {
        let transport = Arc::new(ScriptTransport::default());
        let video = video_format_id();
        transport.add(ump_stream(&[
            fim_part(&video, 1, "video/mp4"),
            header_part(&video, 1, 1, 5, 100),
            data_part(1, b"abcde"),
            end_part(1),
        ]));
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 50, 0)
            .expect("open");
        let failure = data_source.read(&mut [0u8; 4]).expect_err("read must fail");
        assert_eq!(
            Some("Seek position 50 is before block start 100".to_string()),
            failure.error_message
        );
    }

    #[test]
    fn data_source_seek_past_block_end_skips_whole_block() {
        let transport = Arc::new(ScriptTransport::default());
        let video = video_format_id();
        transport.add(ump_stream(&[
            fim_part(&video, 1, "video/mp4"),
            header_part(&video, 1, 1, 5, 0),
            data_part(1, b"abcde"),
            end_part(1),
        ]));
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 20_000);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 5, 0)
            .expect("open");
        let mut buffer = [0u8; 4];
        // The q() fall-through: the whole block is skipped, read yields 0,
        // and the next read sees the end of the session.
        assert_eq!(0, data_source.read(&mut buffer).expect("read"));
        assert_eq!(-1, data_source.read(&mut buffer).expect("read"));
    }

    #[test]
    fn data_source_read_timeout_throws_original_message() {
        let transport = Arc::new(HangingTransport);
        let mut data_source = SabrPlaybackDataSource::new(transport, None, 300);
        data_source
            .open(&sabr_url_for(&video_descriptor(), None), 0, 0)
            .expect("open");
        let failure = data_source.read(&mut [0u8; 4]).expect_err("read must fail");
        assert_eq!(
            Some("UMP data read timeout".to_string()),
            failure.error_message
        );
        data_source.close();
    }
}
