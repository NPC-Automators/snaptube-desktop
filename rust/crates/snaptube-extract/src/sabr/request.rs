//! UMP request session loop, ported from the Kotlin `UmpRequestHelper.kt`
//! (Wave K4b; original `com.snaptube.extractor.pluginlib.youtube.ump.UmpRequestHelper`,
//! EXTRACTOR-RE.md sections 5.3, 7.2, 7.3 and 7.5). Method letters of the
//! original are noted per member.
//!
//! Transport note: the original sends the request body through the host
//! app bridge as base64 with data-encode-type 2 and the custom param
//! use_host_app_request=TRUE (the host executes the HTTP call). This port
//! sends the raw body bytes through the [`SabrTransport`] seam with the
//! same headers - the same wire outcome at the server.
//!
//! Shape note: the Kotlin original is a `suspend` loop because its
//! transport is a coroutine bridge; the Kotlin desktop port itself bridges
//! to a blocking `InputStream`, and the Rust [`UmpStreamReader`] is sync
//! over [`std::io::Read`], so this port is synchronous throughout.

use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use super::state::{
    ConsumedRange, FormatState, SessionEvent, UmpException, UmpResponseSummary, UmpSessionState,
};
use super::ump::UmpStreamReader;
use super::wire::{
    ClientAbrState, ClientInfo, EnabledTrackTypes, FormatId, StreamerContext,
    VideoPlaybackAbrRequest,
};

/// The HTTP seam: POST `body` to `url` with `headers`, returning the
/// response stream.
pub trait SabrTransport: Send + Sync {
    fn post(
        &self,
        url: &str,
        headers: &[(String, String)],
        body: &[u8],
    ) -> Result<Box<dyn Read + Send>, UmpException>;
}

/// The PO-token seam (mirrors the callback role of youtube/ump/a.java):
/// return the current GVS PO token, or `None`/empty on failure.
/// `bypass_cache` is true when a token is already held.
pub trait SabrPoTokenCallback: Send + Sync {
    fn refresh_po_token(&self, bypass_cache: bool) -> Option<String>;
}

/// The sleep seam so tests never really sleep.
pub trait SabrSleeper: Send + Sync {
    fn sleep(&self, ms: i64);
}

/// The default [`SabrSleeper`]: a real `std::thread::sleep`.
pub struct ThreadSleeper;

impl SabrSleeper for ThreadSleeper {
    fn sleep(&self, ms: i64) {
        if ms > 0 {
            std::thread::sleep(Duration::from_millis(ms as u64));
        }
    }
}

/// The data-source-facing callbacks of section 5.3 (UmpRequestHelper.b in
/// the original).
pub trait UmpRequestListener {
    /// b(b75): a block was promoted for this format (end-of-media).
    fn on_format_ready(&mut self, state: &FormatState);

    /// a(UmpException): the terminal, normalised error (delivered once,
    /// then rethrown by `run`).
    fn on_error(&mut self, e: &UmpException);

    /// onFinish(): the session completed.
    fn on_finish(&mut self);
}

/// Port of `UmpRequestHelper`: drives the UMP request rounds against one
/// [`UmpSessionState`], applying the protect-code ladder, the transport
/// retry and the stall ladder exactly as written in the original.
///
/// Constructor note (evidence: EXTRACTOR-RE.md section 7.5): in the
/// original, the 5th constructor argument is esb.g() - the `pot` URI
/// parameter, i.e. the INITIAL GVS PO token - and it is stored in the
/// helper's token field (j), not used as a video id. This port keeps the
/// task-specified `video_id` parameter (stored, unused by the loop,
/// exactly as no video id is used by the original loop) and takes the
/// initial token separately as `initial_po_token`.
pub struct UmpRequestHelper {
    /// The session state (xrb), exposed so the data source and tests can
    /// inspect it.
    pub state: UmpSessionState,
    pub listener: Option<Box<dyn UmpRequestListener + Send>>,
    /// Log seam for failures the original only logs (K5-D): currently the
    /// Q() pre-emptive-refresh failure in `on_non_empty_protect`. `None`
    /// (the default) preserves the previous no-logger behaviour.
    pub swallowed_error_log: Option<Box<dyn FnMut(&str) + Send>>,
    /// Stored for parity with the original constructor; see the note on
    /// `initial_po_token` in the type docs.
    pub video_id: String,

    current_base_url: String, // helper.i - redirect target replaces it (xrb.a.b)
    ustreamer_config_base64: String,
    video_format_id: Option<FormatId>,
    audio_format_id: Option<FormatId>,
    transport: Arc<dyn SabrTransport>,
    po_token_callback: Option<Arc<dyn SabrPoTokenCallback>>,
    sleeper: Arc<dyn SabrSleeper>,
    sticky_resolution: i32,
    current_po_token: String, // helper.j

    cancelled: AtomicBool, // helper.g (AtomicBoolean)

    request_counter: i32, // helper.f14o (o in the decompile's naming)

    // helper.k: current player_time_ms; -1 until set_start_time_ms is called (X()).
    player_time_ms: i64,

    // helper.l: "anchor from scratch" flag used by T(); set by the first X() call.
    anchor_from_scratch: bool,

    // helper.m: whether X() has ever been called.
    start_time_set: bool,

    // helper.t: completion mode (W()); no caller in the filtered data
    // source, so it stays false in the original build - see set_completion_mode.
    completion_mode: bool,

    // helper.u: consecutive stall rounds (D()).
    stall_rounds: i32,

    /// The headers of P(), minus Content-Length (left to the transport,
    /// which knows the body). Order mirrors the Kotlin `linkedMapOf`.
    headers: Vec<(String, String)>,
}

impl UmpRequestHelper {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        base_url: String,
        ustreamer_config_base64: String,
        video_format_id: Option<FormatId>,
        audio_format_id: Option<FormatId>,
        video_id: String,
        transport: Arc<dyn SabrTransport>,
        po_token_callback: Option<Arc<dyn SabrPoTokenCallback>>,
        sleeper: Arc<dyn SabrSleeper>,
        sticky_resolution: i32,
        initial_po_token: String,
    ) -> Self {
        let headers = vec![
            ("Accept".to_string(), "application/vnd.yt-ump".to_string()),
            ("Accept-Language".to_string(), "*".to_string()),
            ("Accept-Encoding".to_string(), "identity".to_string()),
            (
                "User-Agent".to_string(),
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 \
                 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36"
                    .to_string(),
            ),
            (
                "Content-Type".to_string(),
                "application/x-protobuf".to_string(),
            ),
        ];
        UmpRequestHelper {
            state: UmpSessionState::default(),
            listener: None,
            swallowed_error_log: None,
            video_id,
            current_base_url: base_url,
            ustreamer_config_base64,
            video_format_id,
            audio_format_id,
            transport,
            po_token_callback,
            sleeper,
            sticky_resolution,
            current_po_token: initial_po_token,
            cancelled: AtomicBool::new(false),
            request_counter: 1,
            player_time_ms: -1,
            anchor_from_scratch: true,
            start_time_set: false,
            completion_mode: false,
            stall_rounds: 0,
            headers,
        }
    }

    // -- xrb.a wiring (the helper processes the session events itself) ---

    /// xrb.a.a: empty in the original - parse errors surface via the
    /// rethrow, not this callback.
    fn on_session_error(&mut self, _e: &UmpException) {}

    /// xrb.a.b: the redirect target becomes the base URL of the next request.
    fn on_session_redirect(&mut self, url: &str) {
        self.current_base_url = url.to_string();
    }

    /// xrb.a.c: forward format-ready to the data-source listener.
    fn on_session_format_ready(&mut self, format: &FormatState) {
        if let Some(listener) = &mut self.listener {
            listener.on_format_ready(format);
        }
    }

    /// xrb.a.e: empty stub in the original.
    fn on_session_formats_changed(&mut self, _formats: &[FormatState]) {}

    fn process_event(&mut self, event: &SessionEvent) {
        match event {
            SessionEvent::Error(e) => self.on_session_error(e),
            SessionEvent::Redirect(url) => self.on_session_redirect(url),
            SessionEvent::FormatReady(format) => self.on_session_format_ready(format),
            SessionEvent::FormatsChanged(formats) => self.on_session_formats_changed(formats),
        }
    }

    // -- public controls -------------------------------------------------

    /// X(): set the start position; clamps to >= 0. The first call also
    /// fixes the T() anchor mode.
    pub fn set_start_time_ms(&mut self, ms: i64) {
        self.player_time_ms = ms.max(0);
        if !self.start_time_set {
            self.anchor_from_scratch = self.player_time_ms <= 0;
            self.start_time_set = true;
        }
    }

    /// W(z): completion mode. In the original build nothing calls W(), so
    /// completion is xi9.g() alone and the stall ladder in D() is inert;
    /// enabling it here turns on the full-coverage completion test and
    /// the -12/-14 stall ladder exactly as written in the decompile.
    pub fn set_completion_mode(&mut self, enabled: bool) {
        self.completion_mode = enabled;
    }

    /// r(): cancel the session. In-flight parses abort at the next part;
    /// see `run` for the -7 path.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn current_player_time_ms(&self) -> i64 {
        self.player_time_ms
    }

    pub fn current_po_token_length(&self) -> usize {
        self.current_po_token.len()
    }

    // -- the session loop (call()) ---------------------------------------

    /// Port of call(). Drives `execute_rounds` until completion, applying
    /// the stall ladder (D()) between round batches.
    ///
    /// Divergence from the original, deliberate and documented in the
    /// Kotlin port: the original runs on an executor as a Callable, so
    /// its terminal error is delivered ONLY via the listener callback
    /// (b.a) and call() returns null. This port delivers the same
    /// normalised UmpException to `listener.on_error` once AND returns
    /// it as `Err`, so callers cannot miss it.
    ///
    /// Cancellation: the original's Future.cancel(true) interrupts the
    /// worker thread, and the resulting InterruptedException normalises
    /// to -7 via a0(). A sync port has no thread to interrupt here, so a
    /// cancel observed before the loop starts raises the same -7
    /// directly; a cancel observed mid-parse raises the same -7 from the
    /// part callback (J()), with the original's message.
    pub fn run(&mut self) -> Result<(), UmpException> {
        match self.run_session() {
            Ok(()) => Ok(()),
            Err(e) => {
                let ue = self.normalize_error(e);
                if let Some(listener) = &mut self.listener {
                    listener.on_error(&ue);
                }
                Err(ue)
            }
        }
    }

    fn run_session(&mut self) -> Result<(), UmpException> {
        if self.is_cancelled() {
            return Err(UmpException::new(-7, "request cancelled"));
        }
        if self.player_time_ms < 0 {
            return Ok(());
        }
        let mut last_seq_received = false; // zG in call(): xi9.g() of any round so far
        loop {
            if self.is_cancelled() {
                return Ok(()); // loop-top check in call(): silent return
            }
            // `None` = cancelled inside the transport retry.
            let summary = match self.execute_rounds()? {
                Some(summary) => summary,
                None => return Ok(()),
            };
            last_seq_received = last_seq_received || summary.has_last_sequence();
            let complete = if !self.completion_mode {
                summary.has_last_sequence()
            } else {
                last_seq_received && self.all_formats_at_final_segment()
            };
            if complete {
                if let Some(listener) = &mut self.listener {
                    listener.on_finish();
                }
                return Ok(());
            }
            if self.check_stall(last_seq_received)? {
                return Ok(());
            }
        }
    }

    /// a0(): error normalisation - UmpException passes through; cancelled
    /// becomes -7; else -100 with the root cause.
    ///
    /// In this sync port every error source already surfaces as an
    /// [`UmpException`]: the transport seam wraps its I/O failures (the
    /// -100 root-cause form is produced at that seam, mirroring the third
    /// branch), and the mid-parse cancel raises -7 directly at J(). What
    /// reaches this function is therefore always the first branch.
    fn normalize_error(&self, e: UmpException) -> UmpException {
        e
    }

    // -- x(): the request-round loop (<= 10 rounds) ----------------------

    fn execute_rounds(&mut self) -> Result<Option<UmpResponseSummary>, UmpException> {
        let mut sps_retry_count = 0; // i in x()
        let mut last_summary: Option<UmpResponseSummary> = None;
        let mut round = 1; // i2 in x()
        while round <= 10 {
            self.sleep_backoff(round);
            let summary = match self.post_with_transport_retry()? {
                Some(summary) => summary,
                None => return Ok(None),
            };
            if !self.is_empty_response(&summary) {
                self.on_non_empty_protect(&summary, round);
                return Ok(Some(summary));
            }
            match self.empty_follow_up(&summary, round, sps_retry_count)? {
                FollowUp::SpsRetry => sps_retry_count += 1,
                FollowUp::RequestRoundRetry => round += 1,
                FollowUp::None => {
                    self.state.full_reset();
                    return Err(UmpException::new(
                        -10,
                        self.empty_response_message(&summary, round),
                    ));
                }
            }
            last_summary = Some(summary);
        }
        let summary = match last_summary {
            Some(summary) => summary,
            None => {
                return Err(UmpException::new(
                    -100,
                    "executeWithRetry finished unexpectedly",
                ))
            }
        };
        self.state.full_reset();
        if self.is_protect_retryable(summary.protect_code) {
            return Err(UmpException::new(
                -11,
                self.after_rounds_protect_message(summary.protect_code, 10, sps_retry_count),
            ));
        }
        Err(UmpException::new(
            -10,
            self.after_rounds_message(&summary, 10),
        ))
    }

    /// F(xi9): the empty-response test; its shape depends on completion mode (t).
    fn is_empty_response(&self, summary: &UmpResponseSummary) -> bool {
        if !self.completion_mode {
            return summary.is_empty();
        }
        let formats = &summary.formats;
        if formats.is_empty() {
            return true;
        }
        formats.iter().all(|f| f.pending_sorted().is_empty())
    }

    /// B(xi9, round, spsRetryCount): the empty-response policy branch.
    fn empty_follow_up(
        &mut self,
        summary: &UmpResponseSummary,
        round: i32,
        sps_retry_count: i32,
    ) -> Result<FollowUp, UmpException> {
        let protect_code = summary.protect_code;
        if protect_code == 3 {
            self.check_sps_cap(protect_code, round, sps_retry_count)?;
            self.refresh_token(protect_code, round, "empty-response")?;
            return Ok(FollowUp::SpsRetry);
        }
        if protect_code == 2 {
            self.check_sps_cap(protect_code, round, sps_retry_count)?;
            self.refresh_token_or_keep(protect_code, round)?;
            self.sleep_protect2_floor(round);
            return Ok(FollowUp::SpsRetry);
        }
        if !self.can_progress_by_protocol(summary) {
            return Ok(FollowUp::None);
        }
        Ok(FollowUp::RequestRoundRetry)
    }

    /// I(xi9): redirect-flagged or active SABR contexts present.
    fn can_progress_by_protocol(&self, summary: &UmpResponseSummary) -> bool {
        summary.has_redirect() || !self.state.active_context_types.is_empty()
    }

    /// C(xi9, round): non-empty responses with protectCode 2/3 get a
    /// best-effort pre-emptive refresh.
    fn on_non_empty_protect(&mut self, summary: &UmpResponseSummary, round: i32) {
        let protect_code = summary.protect_code;
        if !self.is_protect_retryable(protect_code) {
            return;
        }
        // Q(): failures are logged only, never thrown.
        if self.po_token_callback.is_none() {
            return;
        }
        if let Err(e) = self.refresh_token(protect_code, round, "non-empty-response") {
            // K5-D: the original LOGS this failure (it is not a silent
            // swallow). This file has no logger, so the failure is
            // surfaced through the [swallowed_error_log] seam (settable
            // by the host/tests) instead of being dropped; the control
            // flow is unchanged - Q() never throws.
            if let Some(log) = &mut self.swallowed_error_log {
                log(&format!(
                    "onNonEmptyProtect refresh failed (round={round}): {e}"
                ));
            }
        }
    }

    /// H(code): protect codes that trigger a token refresh.
    fn is_protect_retryable(&self, code: i32) -> bool {
        code == 2 || code == 3
    }

    /// v(code, round, spsRetryCount): refresh-driven retries are capped at 5.
    fn check_sps_cap(
        &self,
        protect_code: i32,
        round: i32,
        sps_retry_count: i32,
    ) -> Result<(), UmpException> {
        if sps_retry_count >= 5 {
            return Err(UmpException::new(
                -11,
                self.sps_cap_message(protect_code, round, sps_retry_count),
            ));
        }
        Ok(())
    }

    /// R(round, code): like S() but keeps the current token when no
    /// callback is configured.
    fn refresh_token_or_keep(
        &mut self,
        protect_code: i32,
        round: i32,
    ) -> Result<(), UmpException> {
        if self.po_token_callback.is_some() {
            self.refresh_token(protect_code, round, "empty-response")?;
        }
        Ok(())
    }

    /// S(round, code, trigger): the token refresh. bypassCache is true
    /// when a token is already held. No callback or an empty result both
    /// become -11 with the original's messages. (The Kotlin callback can
    /// also throw, which becomes -11 "refresh poToken fail: ..."; the
    /// Rust seam is infallible - failure is reported as `None`/empty -
    /// so that message has no counterpart here.)
    fn refresh_token(
        &mut self,
        protect_code: i32,
        round: i32,
        _trigger: &str,
    ) -> Result<(), UmpException> {
        let callback = match &self.po_token_callback {
            Some(callback) => Arc::clone(callback),
            None => {
                return Err(UmpException::new(
                    -11,
                    self.no_callback_message(protect_code, round),
                ))
            }
        };
        let bypass_cache = !self.current_po_token.is_empty();
        let refreshed = callback.refresh_po_token(bypass_cache);
        match refreshed {
            Some(refreshed) if !refreshed.is_empty() => {
                self.current_po_token = refreshed;
                Ok(())
            }
            _ => Err(UmpException::new(
                -11,
                format!("protectCode = {protect_code}, refresh poToken empty"),
            )),
        }
    }

    /// i(round): protectCode-2 wait - the server backoff is slept at the
    /// next round's Z(); only the 500 ms floor is slept here.
    fn sleep_protect2_floor(&self, _round: i32) {
        if self.state.backoff_time_ms <= 0 {
            self.sleeper.sleep(500);
        }
    }

    /// Z(round): sleep the server-supplied backoff at the start of every round.
    fn sleep_backoff(&self, _round: i32) {
        let backoff = self.state.backoff_time_ms;
        if backoff > 0 {
            self.sleeper.sleep(backoff as i64);
        }
    }

    // -- z(): outer transport retry (<= 2 retries) ------------------------

    /// s(i): min(2^(i-1) * 500, 8000) ms - 500, 1000 for the two retries.
    fn backoff_for_retry(&self, retry: i32) -> i64 {
        (500i64 << (retry - 1)).min(8000)
    }

    fn post_with_transport_retry(&mut self) -> Result<Option<UmpResponseSummary>, UmpException> {
        let mut retries = 0;
        loop {
            match self.do_post() {
                Ok(summary) => return Ok(Some(summary)),
                Err(e) => {
                    if self.is_cancelled() {
                        return Ok(None);
                    }
                    if e.error_code == -11 {
                        return Err(e); // G(e): -11 is never retried here
                    }
                    if retries >= 2 {
                        return Err(e);
                    }
                    retries += 1;
                    let delay = self.backoff_for_retry(retries);
                    self.sleeper.sleep(delay);
                }
            }
        }
    }

    /// y(): build URL + body, POST, parse the response stream.
    fn do_post(&mut self) -> Result<UmpResponseSummary, UmpException> {
        let url = self.build_request_url();
        let body = self.build_request_body();
        let stream = self.transport.post(&url, &self.headers, &body)?;
        self.parse_response(stream)
    }

    /// O(stream): reset, parse parts into the state, snapshot the summary.
    ///
    /// Adaptation: the R6 [`UmpStreamReader::read_parts`] callback cannot
    /// return an error (the Kotlin callback throws), so the first failure
    /// - the J() cancel guard or a dispatch error - is captured, later
    /// parts are skipped, and the error is rethrown after the reader
    /// returns, which is the same terminal outcome.
    fn parse_response<R: Read>(
        &mut self,
        reader: R,
    ) -> Result<UmpResponseSummary, UmpException> {
        self.state.reset_for_next_response();
        let mut parse_error: Option<UmpException> = None;
        {
            let mut events: Vec<SessionEvent> = Vec::new();
            {
                let state = &mut self.state;
                let cancelled = &self.cancelled;
                let mut ump_reader = UmpStreamReader::new(reader);
                ump_reader.read_parts(|part| {
                    if parse_error.is_some() {
                        return;
                    }
                    // J(j28): the cancel guard inside the parse loop.
                    if cancelled.load(Ordering::SeqCst) {
                        parse_error = Some(UmpException::new(-7, "请求被取消（解析时）"));
                        return;
                    }
                    match state.dispatch(&part) {
                        Ok(part_events) => events.extend(part_events),
                        Err(e) => parse_error = Some(e),
                    }
                });
            }
            for event in &events {
                self.process_event(event);
            }
        }
        if let Some(e) = parse_error {
            return Err(e);
        }
        let mut formats = self.state.formats_list();
        // A(list): every format's external player time becomes the current player_time_ms.
        for format in &mut formats {
            format.player_time_external = self.player_time_ms;
        }
        Ok(UmpResponseSummary {
            formats,
            protect_code: self.state.protect_code,
            redirect_url: self.state.redirect_url.clone(),
            playback_cookie: self.state.playback_cookie.clone(),
        })
    }

    // -- p() / o(): request construction ---------------------------------

    /// p(): base URL + "&cver=2.20250701.09.00&rn=" + counter++.
    fn build_request_url(&mut self) -> String {
        let counter = self.request_counter;
        self.request_counter += 1;
        format!("{}&cver=2.20250701.09.00&rn={}", self.current_base_url, counter)
    }

    /// o(): the VideoPlaybackAbrRequest for the next round, encoded.
    fn build_request_body(&mut self) -> Vec<u8> {
        let formats = self.state.formats_list();
        let request = VideoPlaybackAbrRequest {
            client_abr_state: Some(ClientAbrState {
                sticky_resolution: Some(if self.sticky_resolution > 0 {
                    self.sticky_resolution
                } else {
                    360
                }),
                player_time_ms: Some(self.player_time_ms.max(0)),
                visibility: Some(1),
                playback_rate: Some(1.0),
                client_viewport_is_flexible: Some(false),
                enabled_track_types_bitfield: Some(
                    if self.video_format_id.is_some() {
                        EnabledTrackTypes::VideoAndAudio as i32
                    } else {
                        EnabledTrackTypes::AudioOnly as i32
                    },
                ),
                ..Default::default()
            }),
            selected_format_ids: formats.iter().filter_map(|f| f.format_id.clone()).collect(),
            buffered_ranges: formats.iter().flat_map(|f| f.buffered_ranges()).collect(),
            video_playback_ustreamer_config: decode_base64_or_null(&self.ustreamer_config_base64),
            selected_audio_format_ids: self.audio_format_id.iter().cloned().collect(),
            selected_video_format_ids: self.video_format_id.iter().cloned().collect(),
            streamer_context: Some(StreamerContext {
                client_info: Some(ClientInfo {
                    client_name: Some(1),
                    client_version: Some("2.20250701.09.00".to_string()),
                    ..Default::default()
                }),
                po_token: if self.current_po_token.is_empty() {
                    None
                } else {
                    decode_base64_or_null(&self.current_po_token)
                },
                playback_cookie: self
                    .state
                    .playback_cookie
                    .as_ref()
                    .map(|cookie| cookie.encode()),
                sabr_contexts: self.state.sabr_contexts_for_request(),
                unsent_sabr_contexts: self.state.unsent_sabr_context_types(),
                ..Default::default()
            }),
            field1000: Vec::new(),
            ..Default::default()
        };
        request.encode()
    }

    // -- progress / stall / completion arithmetic (t, u, Y, D, h, T, E) --

    /// Y(): advance player_time_ms to the candidate if it is ahead;
    /// returns whether it advanced.
    fn advance_player_time(&mut self) -> bool {
        let candidate = self.compute_candidate_player_time();
        if candidate < 0 {
            return false;
        }
        if candidate > self.player_time_ms {
            self.player_time_ms = candidate;
            return true;
        }
        false
    }

    /// t(): the candidate player_time_ms - the minimum continuously
    /// covered end time over all formats; -1 while any format cannot
    /// contribute (no formats, no anchor, or a coverage gap).
    fn compute_candidate_player_time(&self) -> i64 {
        let formats = self.state.formats_list();
        if formats.is_empty() {
            return -1;
        }
        let mut min = i64::MAX;
        for format in &formats {
            let ranges = format.consumed_ranges_sorted();
            let mut anchor = format.anchor_seq;
            if anchor == 0 && self.completion_mode && !ranges.is_empty() {
                // t(): with completion mode on and no anchor yet, start
                // from the highest range's start sequence (b75.h().c).
                if let Some(highest) = format.highest_consumed_range() {
                    anchor = highest.start_seq;
                }
            }
            if anchor == 0 {
                return -1;
            }
            let covered = walk_ranges(&ranges, anchor);
            if covered < 0 {
                return -1;
            }
            min = min.min(covered);
        }
        if min == i64::MAX {
            -1
        } else {
            min
        }
    }

    /// D(lastSeqReceived): the stall ladder. Outside completion mode it
    /// only attempts progress and never fails (as in the original, where
    /// W() has no caller). In completion mode, 3 consecutive rounds
    /// without progress are fatal: -14 when the last sequence arrived
    /// but coverage is incomplete, -12 otherwise - unless every format
    /// already reaches its final segment, which is a successful finish.
    /// Returns true when the session finished via the coverage path.
    fn check_stall(&mut self, last_seq_received: bool) -> Result<bool, UmpException> {
        if !self.completion_mode {
            self.advance_player_time();
            return Ok(false);
        }
        if self.advance_player_time() {
            self.stall_rounds = 0;
            return Ok(false);
        }
        self.stall_rounds += 1;
        if self.stall_rounds < 3 {
            return Ok(false);
        }
        if self.all_formats_at_final_segment() {
            if let Some(listener) = &mut self.listener {
                listener.on_finish();
            }
            return Ok(true);
        }
        if last_seq_received {
            return Err(UmpException::new(
                -14,
                format!(
                    "last sequence received but consumed ranges do not continuously cover \
                     sequenceCount after {} stall rounds",
                    self.stall_rounds
                ),
            ));
        }
        Err(UmpException::new(
            -12,
            format!(
                "连续 {} 轮无新分片，player_time_ms 停滞在 {}ms",
                self.stall_rounds, self.player_time_ms
            ),
        ))
    }

    /// h(): every format's consumed ranges reach its final segment (field4).
    fn all_formats_at_final_segment(&self) -> bool {
        let formats = self.state.formats_list();
        if formats.is_empty() {
            return false;
        }
        for format in &formats {
            let ranges = format.consumed_ranges_sorted();
            let start_seq = self.start_seq_for_coverage(&ranges);
            let field4 = format.field4;
            if field4 <= 0 || !covers_final(&ranges, field4 as i64, start_seq) {
                return false;
            }
        }
        true
    }

    /// T(ranges): 1 while anchoring from scratch; else the first
    /// range-with-content's start, at least 1.
    fn start_seq_for_coverage(&self, ranges: &[ConsumedRange]) -> i64 {
        if self.anchor_from_scratch {
            return 1;
        }
        for range in ranges {
            if range.end_seq >= 1 {
                return range.start_seq.max(1);
            }
        }
        1
    }

    // -- message formats (j, k, l, m, n in the original) ------------------
    // These reproduce the original's format strings exactly, including
    // the fullwidth commas in j() and k().

    /// j(xi9, round): the -10 empty-response message.
    fn empty_response_message(&self, summary: &UmpResponseSummary, round: i32) -> String {
        format!(
            "Response empty，protectCode={}，poTokenLength={}，waitTime={}ms，retryCount={}",
            summary.protect_code,
            self.current_po_token_length(),
            self.state.backoff_time_ms,
            round
        )
    }

    /// k(xi9, rounds): the -10 message after the round budget is exhausted.
    fn after_rounds_message(&self, summary: &UmpResponseSummary, rounds: i32) -> String {
        format!(
            "executeWithRetry exceed max request rounds={}，protectCode={}，redirect={}，\
             activeContexts={}，waitTime={}ms，poTokenLength={}",
            rounds,
            summary.protect_code,
            summary.has_redirect(),
            self.state.active_context_types.len(),
            self.state.backoff_time_ms,
            self.current_po_token_length()
        )
    }

    /// l(code, round): the -11 message when a refresh is required but no
    /// callback is configured.
    fn no_callback_message(&self, protect_code: i32, round: i32) -> String {
        format!(
            "protectCode = {}，requestRound={}/10，poTokenLength={}",
            protect_code,
            round,
            self.current_po_token_length()
        )
    }

    /// m(code, rounds, spsRetryCount): the -11 message after the round
    /// budget with protect 2/3.
    fn after_rounds_protect_message(
        &self,
        protect_code: i32,
        rounds: i32,
        sps_retry_count: i32,
    ) -> String {
        format!(
            "protectCode = {}，requestRound={}/10，spsRetryCount={}/5，waitTime={}ms，\
             poTokenLength={}",
            protect_code,
            rounds,
            sps_retry_count,
            self.state.backoff_time_ms,
            self.current_po_token_length()
        )
    }

    /// n(code, round, spsRetryCount): the -11 message when the refresh cap is hit.
    fn sps_cap_message(&self, protect_code: i32, round: i32, sps_retry_count: i32) -> String {
        format!(
            "protectCode = {}，spsRetryCount={}/5，requestRound={}/10，waitTime={}ms，\
             poTokenLength={}",
            protect_code,
            sps_retry_count,
            round,
            self.state.backoff_time_ms,
            self.current_po_token_length()
        )
    }
}

/// Which empty-response follow-up `empty_follow_up` (B) selected.
enum FollowUp {
    None,
    RequestRoundRetry,
    SpsRetry,
}

/// u(ranges, anchor): walk the sorted consumed ranges from the anchor.
/// The first range at or past the anchor must cover it; each following
/// range must start no later than prev.endSeq + 1. Returns the covering
/// range's end time, or -1 if the anchor is not covered.
fn walk_ranges(ranges: &[ConsumedRange], anchor: i64) -> i64 {
    let mut started = false;
    let mut last_end = anchor;
    let mut candidate = -1;
    for range in ranges {
        if range.end_seq >= anchor {
            if started {
                if range.start_seq > last_end + 1 {
                    break;
                }
                if range.end_seq > last_end {
                    candidate = range.end_time_ms();
                }
            } else {
                if range.start_seq > anchor || range.end_seq < anchor {
                    return -1;
                }
                candidate = range.end_time_ms();
                started = true;
            }
            last_end = range.end_seq;
        }
    }
    if started {
        candidate
    } else {
        -1
    }
}

/// E(ranges, finalSeq, startSeq): some range starts at or before
/// startSeq and ends at or after finalSeq.
fn covers_final(ranges: &[ConsumedRange], final_seq: i64, start_seq: i64) -> bool {
    for range in ranges {
        if range.start_seq <= start_seq && range.end_seq >= final_seq {
            return true;
        }
    }
    false
}

/// ByteString.decodeBase64 equivalent: `None` on empty/invalid input.
/// Mirrors `java.util.Base64.getDecoder()`: the standard alphabet, with
/// the final quantum allowed to omit its padding (as the decoder accepts
/// a trailing 2- or 3-character unit).
fn decode_base64_or_null(value: &str) -> Option<Vec<u8>> {
    if value.is_empty() {
        return None;
    }
    let bytes = value.as_bytes();
    let mut end = bytes.len();
    let mut padding = 0;
    while end > 0 && bytes[end - 1] == b'=' {
        end -= 1;
        padding += 1;
    }
    if padding > 2 || end % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(end / 4 * 3 + 3);
    let mut acc: u32 = 0;
    let mut acc_bits = 0;
    for &byte in &bytes[..end] {
        let value = base64_value(byte)?;
        acc = (acc << 6) | value;
        acc_bits += 6;
        if acc_bits >= 8 {
            acc_bits -= 8;
            out.push((acc >> acc_bits) as u8);
        }
    }
    Some(out)
}

fn base64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some((byte - b'A') as u32),
        b'a'..=b'z' => Some((byte - b'a') as u32 + 26),
        b'0'..=b'9' => Some((byte - b'0') as u32 + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sabr::wire::ump_varint;
    use crate::sabr::wire::{
        FormatInitializationMetadata, MediaHeader, SabrRedirect, StreamProtectionStatus,
    };
    use std::collections::VecDeque;
    use std::io::Cursor;
    use std::sync::Mutex;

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

    fn format_id() -> FormatId {
        FormatId {
            itag: Some(137),
            last_modified: Some(123),
            ..Default::default()
        }
    }

    fn fim_part(field4: i32) -> Vec<u8> {
        ump_part(
            42,
            &FormatInitializationMetadata {
                video_id: Some("vid1".to_string()),
                format_id: Some(format_id()),
                end_time_ms: Some(60_000),
                field4: Some(field4),
                mime_type: Some("video/mp4".to_string()),
                ..Default::default()
            }
            .encode(),
        )
    }

    fn header_part(seq: i64, content_length: i64) -> Vec<u8> {
        ump_part(
            20,
            &MediaHeader {
                header_id: Some(1),
                itag: Some(137),
                format_id: Some(format_id()),
                sequence_number: Some(seq),
                start_ms: Some(0),
                duration_ms: Some(4_000),
                content_length: Some(content_length),
                is_init_seg: Some(false),
                ..Default::default()
            }
            .encode(),
        )
    }

    fn data_part(data: &[u8]) -> Vec<u8> {
        let mut payload = vec![1u8];
        payload.extend_from_slice(data);
        ump_part(21, &payload)
    }

    fn end_part() -> Vec<u8> {
        ump_part(22, &[1])
    }

    fn full_response() -> Vec<u8> {
        ump_stream(&[
            fim_part(5),
            header_part(5, 6),
            data_part(b"hello!"),
            end_part(),
        ])
    }

    fn protect_part(status: i32) -> Vec<u8> {
        ump_part(
            58,
            &StreamProtectionStatus {
                status: Some(status),
                ..Default::default()
            }
            .encode(),
        )
    }

    // -- fakes (mirrors of the Kotlin test fakes) --------------------------

    enum FakeOutcome {
        Bytes(Vec<u8>),
        Fail(UmpException),
    }

    #[derive(Default)]
    struct FakeTransport {
        urls: Mutex<Vec<String>>,
        bodies: Mutex<Vec<Vec<u8>>>,
        handlers: Mutex<VecDeque<FakeOutcome>>,
    }

    impl FakeTransport {
        fn push(&self, outcome: FakeOutcome) {
            self.handlers.lock().unwrap().push_back(outcome);
        }
    }

    impl SabrTransport for FakeTransport {
        fn post(
            &self,
            url: &str,
            _headers: &[(String, String)],
            body: &[u8],
        ) -> Result<Box<dyn Read + Send>, UmpException> {
            self.urls.lock().unwrap().push(url.to_string());
            self.bodies.lock().unwrap().push(body.to_vec());
            match self.handlers.lock().unwrap().pop_front() {
                Some(FakeOutcome::Bytes(bytes)) => Ok(Box::new(Cursor::new(bytes))),
                Some(FakeOutcome::Fail(e)) => Err(e),
                None => panic!("FakeTransport: no handler queued"),
            }
        }
    }

    #[derive(Default)]
    struct FakeSleeper {
        sleeps: Mutex<Vec<i64>>,
    }

    impl SabrSleeper for FakeSleeper {
        fn sleep(&self, ms: i64) {
            self.sleeps.lock().unwrap().push(ms);
        }
    }

    struct FakeTokenCallback {
        result: Option<String>,
        bypass_flags: Mutex<Vec<bool>>,
    }

    impl FakeTokenCallback {
        fn new(result: Option<String>) -> Self {
            FakeTokenCallback {
                result,
                bypass_flags: Mutex::new(Vec::new()),
            }
        }
    }

    impl SabrPoTokenCallback for FakeTokenCallback {
        fn refresh_po_token(&self, bypass_cache: bool) -> Option<String> {
            self.bypass_flags.lock().unwrap().push(bypass_cache);
            self.result.clone()
        }
    }

    #[derive(Default)]
    struct RecordingListener {
        ready: Vec<FormatState>,
        errors: Vec<(i32, String)>,
        finished: bool,
    }

    impl UmpRequestListener for RecordingListener {
        fn on_format_ready(&mut self, state: &FormatState) {
            self.ready.push(state.clone());
        }
        fn on_error(&mut self, e: &UmpException) {
            self.errors.push((e.error_code, e.message.clone()));
        }
        fn on_finish(&mut self) {
            self.finished = true;
        }
    }

    /// Lets a test keep a handle on the listener it installs in the helper.
    /// (`Arc<Mutex>` rather than `Rc<RefCell>`: the installed listener
    /// must be `Send` — the helper crosses threads in the playback data
    /// source.)
    struct SharedListener(Arc<std::sync::Mutex<RecordingListener>>);

    impl UmpRequestListener for SharedListener {
        fn on_format_ready(&mut self, state: &FormatState) {
            self.0.lock().unwrap().on_format_ready(state);
        }
        fn on_error(&mut self, e: &UmpException) {
            self.0.lock().unwrap().on_error(e);
        }
        fn on_finish(&mut self) {
            self.0.lock().unwrap().on_finish();
        }
    }

    struct HelperRig {
        helper: UmpRequestHelper,
        transport: Arc<FakeTransport>,
        sleeper: Arc<FakeSleeper>,
    }

    fn new_helper(
        token_callback: Option<Arc<FakeTokenCallback>>,
        initial_po_token: &str,
    ) -> HelperRig {
        let transport = Arc::new(FakeTransport::default());
        let sleeper = Arc::new(FakeSleeper::default());
        let mut helper = UmpRequestHelper::new(
            "https://example.test/ump?x=1".to_string(),
            "AQID".to_string(), // bytes 01 02 03
            Some(format_id()),
            None,
            "vid1".to_string(),
            transport.clone(),
            token_callback.map(|cb| cb as Arc<dyn SabrPoTokenCallback>),
            sleeper.clone(),
            720,
            initial_po_token.to_string(),
        );
        helper.set_start_time_ms(0);
        HelperRig {
            helper,
            transport,
            sleeper,
        }
    }

    fn install_listener(
        helper: &mut UmpRequestHelper,
    ) -> Arc<std::sync::Mutex<RecordingListener>> {
        let recording = Arc::new(std::sync::Mutex::new(RecordingListener::default()));
        helper.listener = Some(Box::new(SharedListener(recording.clone())));
        recording
    }

    // -- UmpRequestHelper ---------------------------------------------------

    #[test]
    fn helper_happy_path_finishes_and_forwards_format_ready() {
        let mut rig = new_helper(None, "");
        rig.transport.push(FakeOutcome::Bytes(full_response()));
        let listener = install_listener(&mut rig.helper);
        rig.helper.run().unwrap();
        let listener = listener.lock().unwrap();
        assert!(listener.finished);
        assert_eq!(1, listener.ready.len());
        assert!(listener.errors.is_empty());
        let urls = rig.transport.urls.lock().unwrap();
        assert_eq!(1, urls.len());
        assert!(urls[0].starts_with("https://example.test/ump?x=1&cver=2.20250701.09.00&rn=1"));
        drop(urls);
        // The request body decodes as a VideoPlaybackAbrRequest carrying the config bytes.
        let bodies = rig.transport.bodies.lock().unwrap();
        let request = VideoPlaybackAbrRequest::decode(&bodies[0]).unwrap();
        assert_eq!(
            Some(vec![1u8, 2, 3]),
            request.video_playback_ustreamer_config
        );
        assert_eq!(
            Some(720),
            request.client_abr_state.as_ref().unwrap().sticky_resolution
        );
        assert_eq!(vec![format_id()], request.selected_video_format_ids);
    }

    #[test]
    fn helper_empty_protect3_refreshes_token_and_retries() {
        let tokens = Arc::new(FakeTokenCallback::new(Some(
            "bmV3VG9rZW4".to_string(), // "newToken" base64
        )));
        let mut rig = new_helper(Some(tokens.clone()), "dG9r");
        rig.transport
            .push(FakeOutcome::Bytes(ump_stream(&[protect_part(3)])));
        rig.transport.push(FakeOutcome::Bytes(full_response()));
        let listener = install_listener(&mut rig.helper);
        rig.helper.run().unwrap();
        assert!(listener.lock().unwrap().finished);
        // bypassCache: a token was already held.
        assert_eq!(vec![true], *tokens.bypass_flags.lock().unwrap());
        assert_eq!(2, rig.transport.urls.lock().unwrap().len());
    }

    #[test]
    fn helper_empty_protect0_throws_minus10_with_formatted_message() {
        let mut rig = new_helper(None, "");
        rig.transport
            .push(FakeOutcome::Bytes(ump_stream(&[protect_part(0)])));
        let listener = install_listener(&mut rig.helper);
        let thrown = rig.helper.run().unwrap_err();
        assert_eq!(-10, thrown.error_code);
        assert_eq!(
            "Response empty，protectCode=0，poTokenLength=0，waitTime=0ms，retryCount=1",
            thrown.message
        );
        let listener = listener.lock().unwrap();
        assert_eq!(1, listener.errors.len());
        assert_eq!(
            (thrown.error_code, thrown.message.clone()),
            listener.errors[0]
        );
    }

    #[test]
    fn helper_refresh_returning_empty_throws_minus11() {
        let tokens = Arc::new(FakeTokenCallback::new(Some(String::new())));
        let mut rig = new_helper(Some(tokens), "");
        rig.transport
            .push(FakeOutcome::Bytes(ump_stream(&[protect_part(3)])));
        let thrown = rig.helper.run().unwrap_err();
        assert_eq!(-11, thrown.error_code);
        assert_eq!("protectCode = 3, refresh poToken empty", thrown.message);
    }

    #[test]
    fn helper_redirect_becomes_next_round_url() {
        let mut rig = new_helper(None, "");
        rig.transport.push(FakeOutcome::Bytes(ump_stream(&[ump_part(
            43,
            &SabrRedirect {
                url: Some("https://example.test/redirect?y=2".to_string()),
                ..Default::default()
            }
            .encode(),
        )])));
        rig.transport.push(FakeOutcome::Bytes(full_response()));
        let listener = install_listener(&mut rig.helper);
        rig.helper.run().unwrap();
        assert!(listener.lock().unwrap().finished);
        let urls = rig.transport.urls.lock().unwrap();
        assert_eq!(2, urls.len());
        assert!(
            urls[1].starts_with("https://example.test/redirect?y=2&cver=2.20250701.09.00&rn=")
        );
    }

    #[test]
    fn helper_transport_retry_backoff500_then1000() {
        let mut rig = new_helper(None, "");
        rig.transport.push(FakeOutcome::Fail(UmpException::new(
            -100,
            "IOException:boom-1",
        )));
        rig.transport.push(FakeOutcome::Fail(UmpException::new(
            -100,
            "IOException:boom-2",
        )));
        rig.transport.push(FakeOutcome::Bytes(full_response()));
        install_listener(&mut rig.helper);
        rig.helper.run().unwrap();
        assert_eq!(vec![500, 1000], *rig.sleeper.sleeps.lock().unwrap());
        assert_eq!(3, rig.transport.urls.lock().unwrap().len());
    }

    #[test]
    fn helper_stall_throws_minus12_in_completion_mode() {
        let mut rig = new_helper(None, "");
        let stall_response = ump_stream(&[
            fim_part(9),
            header_part(1, 3),
            data_part(b"abc"),
            end_part(),
        ]);
        for _ in 0..6 {
            rig.transport
                .push(FakeOutcome::Bytes(stall_response.clone()));
        }
        rig.helper.set_completion_mode(true);
        install_listener(&mut rig.helper);
        let thrown = rig.helper.run().unwrap_err();
        assert_eq!(-12, thrown.error_code);
        assert_eq!(
            "连续 3 轮无新分片，player_time_ms 停滞在 4000ms",
            thrown.message
        );
    }

    #[test]
    fn helper_cancel_before_run_throws_minus7() {
        let mut rig = new_helper(None, "");
        let listener = install_listener(&mut rig.helper);
        rig.helper.cancel();
        let thrown = rig.helper.run().unwrap_err();
        assert_eq!(-7, thrown.error_code);
        assert_eq!(1, listener.lock().unwrap().errors.len());
        assert!(rig.transport.urls.lock().unwrap().is_empty());
    }
}
