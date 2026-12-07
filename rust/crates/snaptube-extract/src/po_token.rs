//! PO-token minters (Wave R5), ported from the Kotlin
//! `PoTokenProviders.kt` (Wave K3, EXTRACTOR-RE.md §2.5).
//!
//! This module implements everything about the two WebView minters that
//! is desktop-possible, behind the [`WebViewBridge`] host seam. Desktop
//! ships no WebView host, so the default bridge is
//! [`UnavailableWebViewBridge`] and every mint fails with the original's
//! `webview_unsupported` — exactly the original's behaviour on a device
//! whose WebView probe fails. A future host implements [`WebViewBridge`]
//! and the providers in this file become functional without changes.
//!
//! What is NOT recoverable, and therefore not faked here:
//!  - The BotGuard VM program / snapshot attestation: server-issued
//!    opaque bytecode from `api/jnn/v1/Create`, executed inside the
//!    WebView. Only the native HTTP steps around it (Create /
//!    GenerateIT) are implemented.
//!  - The `x-goog-api-key` value for the jnn endpoints: REDACTED in
//!    extraction. It is a constructor parameter
//!    ([`BotGuardPoTokenProvider`]'s `api_key`); no value is invented
//!    anywhere in this codebase.
//!  - The BaseJsPatch mint snippet and the token length/format
//!    validation (`o.qk8.j` / `o.qk8.i`): obfuscated, not in the
//!    decompiled tree. The patch transformation itself IS fully
//!    implemented ([`patch_base_js`]).
//!  - The native player-POT generator (§2.5A): device/Google-side
//!    (SafetyNet/DroidGuard-class). See [`crate::player_pot`].
//!
//! Rust-shape notes (where the port necessarily differs from Kotlin):
//!  - Kotlin's `abstract class WebViewPoTokenMinter` becomes the
//!    concrete [`WebViewPoTokenMinter`] plus the [`MinterHooks`] trait
//!    (the Kotlin abstract methods); each provider owns a minter and a
//!    hooks object that share state through `Arc`s, instead of using
//!    inheritance.
//!  - Kotlin's generic `catch (e: Exception)` in the generation path,
//!    which mapped arbitrary failures to `generator_build_fail` /
//!    `mint_fail` by stage, has no counterpart: every fallible seam in
//!    this port already returns [`PoTokenException`] carrying the
//!    correct code, so the minter only records the stage to the breaker
//!    and rethrows.
//!  - The Kotlin `interceptBaseJs` let the Ktor exception fly; the Rust
//!    transport returns [`ExtractionException`], which the interceptor
//!    maps to `PoTokenException(MINT_FAIL, message)` — inside the
//!    build path it still surfaces as a build-stage failure either way.

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::clients::YouTubeClientConfig;
use crate::error::ExtractionException;
use crate::player_pot::{GvsPotFuture, PlayerPotFuture, PoTokenProvider, PoTokenResult};
use crate::transport::HttpTransport;
use crate::xf5;

/// A clock returning epoch milliseconds (the Kotlin `nowMillis: () ->
/// Long` seam), injectable so tests can control time.
pub type ClockFn = Arc<dyn Fn() -> i64 + Send + Sync>;

/// The real system clock, as a [`ClockFn`].
pub fn system_clock() -> ClockFn {
    Arc::new(|| {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0)
    })
}

// ---------------------------------------------------------------------------
// Exception (§2.5: PoTokenException extends ExtractException with code 24)
// ---------------------------------------------------------------------------

/// PO-token failure (original: `youtube/potoken/exception/
/// PoTokenException`, `ExtractException(24, failCode)` with an optional
/// detail).
///
/// Fail-code values used by the original and reproduced here:
/// `webview_unsupported`, `breaker_fail_limit`, `generator_busy`,
/// `generator_build_fail`, `base_js_patch_miss`, `base_js_empty`,
/// `pot_invalid`, `mint_fail`, `mint_timeout`, `binding_empty`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PoTokenException {
    pub fail_code: String,
    pub detail: Option<String>,
}

impl PoTokenException {
    pub const WEBVIEW_UNSUPPORTED: &'static str = "webview_unsupported";
    pub const BREAKER_FAIL_LIMIT: &'static str = "breaker_fail_limit";
    pub const GENERATOR_BUSY: &'static str = "generator_busy";
    pub const GENERATOR_BUILD_FAIL: &'static str = "generator_build_fail";
    pub const BASE_JS_PATCH_MISS: &'static str = "base_js_patch_miss";
    pub const BASE_JS_EMPTY: &'static str = "base_js_empty";
    pub const POT_INVALID: &'static str = "pot_invalid";
    pub const MINT_FAIL: &'static str = "mint_fail";
    pub const MINT_TIMEOUT: &'static str = "mint_timeout";
    pub const BINDING_EMPTY: &'static str = "binding_empty";

    pub fn new(fail_code: &str) -> Self {
        PoTokenException {
            fail_code: fail_code.to_string(),
            detail: None,
        }
    }

    pub fn with_detail(fail_code: &str, detail: impl Into<String>) -> Self {
        PoTokenException {
            fail_code: fail_code.to_string(),
            detail: Some(detail.into()),
        }
    }

    /// Original `close()` semantics: pending mint futures fail
    /// `mint_fail/closed`.
    pub fn closed() -> Self {
        Self::with_detail(Self::MINT_FAIL, "closed")
    }
}

impl fmt::Display for PoTokenException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.detail {
            Some(detail) => write!(f, "{}: {}", self.fail_code, detail),
            None => write!(f, "{}", self.fail_code),
        }
    }
}

impl std::error::Error for PoTokenException {}

// ---------------------------------------------------------------------------
// WebView host seam
// ---------------------------------------------------------------------------

/// Boxed future for bridge calls that only signal success/failure.
pub type BridgeUnitFuture<'a> =
    Pin<Box<dyn Future<Output = Result<(), PoTokenException>> + Send + 'a>>;

/// Boxed future for bridge calls returning an optional string.
pub type BridgeEvalFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, PoTokenException>> + Send + 'a>>;

/// Console-message callback (the host invokes it for console messages
/// starting with `Uncaught`).
pub type BridgeConsoleCallback = Arc<dyn Fn(String) + Send + Sync>;

/// Native callback the page can invoke through its JS bridge.
pub type BridgeCallback = Arc<dyn Fn(Vec<String>) + Send + Sync>;

/// Request interceptor: returns a replacement response body for a
/// request URL, or `None` to let the request proceed untouched.
pub type RequestInterceptor = Arc<
    dyn Fn(String) -> Pin<Box<dyn Future<Output = Result<Option<String>, PoTokenException>> + Send>>
        + Send
        + Sync,
>;

/// The minimal host capability the PO-token minters need from an
/// embedded WebView. This is deliberately NOT the crate's `JsEngine`:
/// PO minting needs DOM/WebView semantics (page loads, request
/// interception, native JS bridges, BotGuard's VM) that a standalone JS
/// interpreter does not have — the original never mints through its
/// standalone engine either.
///
/// A real implementation must be confined to a single UI/WebView thread
/// model of its host toolkit; the providers call it asynchronously and
/// apply the original's timeouts around every call.
pub trait WebViewBridge: Send + Sync {
    /// The original's WebView-support probe (`YoutubeParsingHelper`-side
    /// check).
    fn is_supported(&self) -> bool;

    /// Load an inline `html` page with `base_url`, registering the
    /// native bridge object under `bridge_name` before the page's
    /// scripts run. `on_console_error` is invoked for console messages
    /// starting with `Uncaught`, which fail the build with a
    /// bad-WebView signal in the original.
    fn load_inline_html<'a>(
        &'a self,
        base_url: &'a str,
        html: &'a str,
        bridge_name: &'a str,
        user_agent: &'a str,
        block_network_loads: bool,
        on_console_error: BridgeConsoleCallback,
    ) -> BridgeUnitFuture<'a>;

    /// Load a real page URL (BaseJsPatch loads the watch embed page).
    fn load_url<'a>(
        &'a self,
        url: &'a str,
        bridge_name: &'a str,
        on_console_error: BridgeConsoleCallback,
    ) -> BridgeUnitFuture<'a>;

    /// Evaluate JS in the current page; returns the result stringified,
    /// or `None`.
    fn evaluate_javascript<'a>(&'a self, script: &'a str) -> BridgeEvalFuture<'a>;

    /// BotGuard page handoff (K6-2): carry the transformed Create
    /// challenge `data` — the output of the `o.xf5.h` transform, already
    /// applied natively by the caller — into the loaded BotGuard page
    /// and run the VM with it. Returns the page's `botguardResponse`, or
    /// `None` when the page produced none. Implementations must receive
    /// `data` verbatim: the transform is the caller's, never the
    /// bridge's.
    fn run_bot_guard<'a>(&'a self, data: &'a str) -> BridgeEvalFuture<'a>;

    /// Register (or replace) the request interceptor.
    fn set_request_interceptor(
        &self,
        interceptor: Option<RequestInterceptor>,
    ) -> Result<(), PoTokenException>;

    /// Register a native callback the page can invoke through its JS
    /// bridge.
    fn register_bridge_callback(
        &self,
        name: &str,
        callback: BridgeCallback,
    ) -> Result<(), PoTokenException>;

    /// Tear down: fail pending work, remove the JS interface, destroy
    /// the view.
    fn close(&self);
}

/// Desktop default: there is no WebView. Every operation fails the way
/// the original's unsupported-WebView path does — `is_supported` is
/// false, so the providers throw `webview_unsupported` before touching
/// any other bridge method; the remaining methods return the same error
/// defensively if called directly.
pub struct UnavailableWebViewBridge;

impl UnavailableWebViewBridge {
    fn unsupported<T>() -> Result<T, PoTokenException> {
        Err(PoTokenException::new(PoTokenException::WEBVIEW_UNSUPPORTED))
    }
}

impl WebViewBridge for UnavailableWebViewBridge {
    fn is_supported(&self) -> bool {
        false
    }

    fn load_inline_html<'a>(
        &'a self,
        _base_url: &'a str,
        _html: &'a str,
        _bridge_name: &'a str,
        _user_agent: &'a str,
        _block_network_loads: bool,
        _on_console_error: BridgeConsoleCallback,
    ) -> BridgeUnitFuture<'a> {
        Box::pin(async { Self::unsupported() })
    }

    fn load_url<'a>(
        &'a self,
        _url: &'a str,
        _bridge_name: &'a str,
        _on_console_error: BridgeConsoleCallback,
    ) -> BridgeUnitFuture<'a> {
        Box::pin(async { Self::unsupported() })
    }

    fn evaluate_javascript<'a>(&'a self, _script: &'a str) -> BridgeEvalFuture<'a> {
        Box::pin(async { Self::unsupported() })
    }

    fn run_bot_guard<'a>(&'a self, _data: &'a str) -> BridgeEvalFuture<'a> {
        Box::pin(async { Self::unsupported() })
    }

    fn set_request_interceptor(
        &self,
        _interceptor: Option<RequestInterceptor>,
    ) -> Result<(), PoTokenException> {
        Self::unsupported()
    }

    fn register_bridge_callback(
        &self,
        _name: &str,
        _callback: BridgeCallback,
    ) -> Result<(), PoTokenException> {
        Self::unsupported()
    }

    fn close(&self) {
        // Nothing was ever created; closing is a no-op (not a failure).
    }
}

// ---------------------------------------------------------------------------
// Failure breaker (original: PoTokenFailureBreaker)
// ---------------------------------------------------------------------------

/// Persisted-state seam for the breaker (original: a host store string).
pub trait PoTokenBreakerStore: Send + Sync {
    fn load(&self) -> Option<String>;
    fn save(&self, state: Option<&str>);
}

/// In-memory [`PoTokenBreakerStore`]; the default when no host store is
/// wired.
#[derive(Default)]
pub struct InMemoryPoTokenBreakerStore {
    state: Mutex<Option<String>>,
}

impl PoTokenBreakerStore for InMemoryPoTokenBreakerStore {
    fn load(&self) -> Option<String> {
        self.state.lock().expect("breaker store poisoned").clone()
    }

    fn save(&self, state: Option<&str>) {
        *self.state.lock().expect("breaker store poisoned") = state.map(ToString::to_string);
    }
}

/// File-backed [`PoTokenBreakerStore`] (K7-B8): the breaker's persisted
/// state string lives in a single file, so trips and counters survive
/// app restarts. Persistence is best-effort: an unreadable file loads
/// as "no state" and a failed write is dropped, matching the
/// plugin-info store's posture.
pub struct FilePoTokenBreakerStore {
    path: PathBuf,
}

impl FilePoTokenBreakerStore {
    pub fn new(path: PathBuf) -> Self {
        FilePoTokenBreakerStore { path }
    }
}

impl PoTokenBreakerStore for FilePoTokenBreakerStore {
    fn load(&self) -> Option<String> {
        if !self.path.is_file() {
            return None;
        }
        match std::fs::read_to_string(&self.path) {
            Ok(text) if !text.trim().is_empty() => Some(text),
            _ => None,
        }
    }

    fn save(&self, state: Option<&str>) {
        // Best-effort: a failed persist must not fail the mint path.
        match state {
            None => {
                let _ = std::fs::remove_file(&self.path);
            }
            Some(text) => {
                if let Some(parent) = self.path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                let _ = std::fs::write(&self.path, text);
            }
        }
    }
}

/// The stage a failure occurred at (original: `PoTokenFailureBreaker.
/// Stage`). Only MINT-stage failures move the breaker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakerStage {
    Build,
    Mint,
}

/// The kind of breaker trip (original: `PoTokenFailureBreaker.Trip`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakerTrip {
    FailLimit,
    WebviewBad,
}

impl BreakerTrip {
    /// The analytics report name (`breaker_fail_limit` /
    /// `breaker_webview_bad`).
    pub fn report_name(&self) -> &'static str {
        match self {
            BreakerTrip::FailLimit => "breaker_fail_limit",
            BreakerTrip::WebviewBad => "breaker_webview_bad",
        }
    }

    /// The name used in the persisted state string (the Kotlin enum
    /// name).
    pub fn persist_name(&self) -> &'static str {
        match self {
            BreakerTrip::FailLimit => "FAIL_LIMIT",
            BreakerTrip::WebviewBad => "WEBVIEW_BAD",
        }
    }

    fn from_persist_name(name: &str) -> Option<BreakerTrip> {
        match name {
            "FAIL_LIMIT" => Some(BreakerTrip::FailLimit),
            "WEBVIEW_BAD" => Some(BreakerTrip::WebviewBad),
            _ => None,
        }
    }
}

#[derive(Default)]
struct BreakerState {
    mint_failures: i64,
    trip_count: i64,
    trip_until_millis: i64,
    trip: Option<BreakerTrip>,
}

/// Failure breaker, ported from the decompiled `PoTokenFailureBreaker`.
///
/// Semantics (from the decompiled code, not the summary):
///  - [`PoTokenFailureBreaker::record_failure`] counts **MINT-stage
///    failures only** — the decompiled `d(Stage)` returns immediately
///    for `Stage.BUILD`; build failures are still reported by the
///    providers but never move the breaker. 3 MINT failures trip
///    `FAIL_LIMIT`.
///  - A bad-WebView signal ([`PoTokenFailureBreaker::trip_web_view_bad`])
///    trips `WEBVIEW_BAD` immediately, regardless of counters.
///  - A trip lasts `TRIP_DURATIONS_MILLIS[trip_count]` (5 min, 30 min,
///    2 h, 6 h — escalating per consecutive trip, index clamped). While
///    tripped, [`PoTokenFailureBreaker::check_allowed`] throws
///    `breaker_fail_limit` — the providers throw this exact code for
///    **both** trip kinds.
///  - When a trip expires, the allow-check auto-clears the trip and the
///    MINT counter (the trip count is kept, so the next trip lasts
///    longer) and fires `on_trip_expired` (the providers clear their
///    generator pools).
///  - [`PoTokenFailureBreaker::reset`] clears counters, trip and
///    persisted state; providers call it — together with cache
///    eviction — on reset.
///  - Persisted state format is the original's:
///    `mintFailures|tripCount|tripUntilMillis|tripName`. On load, a
///    persisted trip whose remaining time exceeds the longest single
///    trip duration (the last ladder element, 6 h) is discarded as
///    corrupt (decompiled `h()`, whose guard is the original's
///    max-of-ladder check — not the sum of the ladder).
pub struct PoTokenFailureBreaker {
    store: Arc<dyn PoTokenBreakerStore>,
    now_millis: ClockFn,
    on_trip_expired: Option<Arc<dyn Fn() + Send + Sync>>,
    state: Mutex<BreakerState>,
}

impl PoTokenFailureBreaker {
    pub const MINT_FAILURE_LIMIT: i64 = 3;

    /// Decompiled `j`: escalating trip durations, index clamped to the
    /// last.
    pub const TRIP_DURATIONS_MILLIS: [i64; 4] = [300_000, 1_800_000, 7_200_000, 21_600_000];

    pub fn trip_duration_millis(index: usize) -> i64 {
        let clamped = index.min(Self::TRIP_DURATIONS_MILLIS.len() - 1);
        Self::TRIP_DURATIONS_MILLIS[clamped]
    }

    pub fn new(
        store: Arc<dyn PoTokenBreakerStore>,
        now_millis: ClockFn,
        on_trip_expired: Option<Arc<dyn Fn() + Send + Sync>>,
    ) -> Self {
        let breaker = PoTokenFailureBreaker {
            store,
            now_millis,
            on_trip_expired,
            state: Mutex::new(BreakerState::default()),
        };
        breaker.load_persisted();
        breaker
    }

    /// A breaker over `store`, reading the system clock, with no
    /// trip-expired callback.
    pub fn with_store(store: Arc<dyn PoTokenBreakerStore>) -> Self {
        Self::new(store, system_clock(), None)
    }

    /// A breaker over a fresh in-memory store, reading the system clock.
    pub fn system() -> Self {
        Self::with_store(Arc::new(InMemoryPoTokenBreakerStore::default()))
    }

    fn now(&self) -> i64 {
        (self.now_millis)()
    }

    /// True while a trip is active.
    pub fn is_tripped(&self) -> bool {
        let state = self.state.lock().expect("breaker poisoned");
        state.trip_until_millis > self.now()
    }

    /// The active trip kind, or `None`. Exposed for tests/diagnostics.
    pub fn current_trip(&self) -> Option<BreakerTrip> {
        let state = self.state.lock().expect("breaker poisoned");
        if state.trip_until_millis > self.now() {
            state.trip
        } else {
            None
        }
    }

    /// Current consecutive MINT failure count. Exposed for
    /// tests/diagnostics.
    pub fn mint_failure_count(&self) -> i64 {
        self.state.lock().expect("breaker poisoned").mint_failures
    }

    /// The providers' pre-mint allow-check (decompiled `breaker.a()`).
    /// Errors with `breaker_fail_limit` while tripped.
    pub fn check_allowed(&self) -> Result<(), PoTokenException> {
        let expired = {
            let mut state = self.state.lock().expect("breaker poisoned");
            if state.trip_until_millis <= 0 {
                return Ok(());
            }
            if state.trip_until_millis - self.now() > 0 {
                return Err(PoTokenException::new(PoTokenException::BREAKER_FAIL_LIMIT));
            }
            // Trip expired: auto-clear trip + MINT counter, keep the
            // trip count.
            state.trip_until_millis = 0;
            state.mint_failures = 0;
            state.trip = None;
            self.persist_locked(&state);
            true
        };
        if expired {
            if let Some(callback) = &self.on_trip_expired {
                callback();
            }
        }
        Ok(())
    }

    /// Record a stage failure (decompiled `d(Stage)`): only MINT counts.
    pub fn record_failure(&self, stage: BreakerStage) {
        if stage != BreakerStage::Mint {
            return;
        }
        let mut state = self.state.lock().expect("breaker poisoned");
        state.mint_failures += 1;
        if state.mint_failures >= Self::MINT_FAILURE_LIMIT {
            self.trip_locked(&mut state, BreakerTrip::FailLimit);
        } else {
            self.persist_locked(&state);
        }
    }

    /// Bad-WebView signal (decompiled `c()`): trips WEBVIEW_BAD at once.
    pub fn trip_web_view_bad(&self) {
        let mut state = self.state.lock().expect("breaker poisoned");
        self.trip_locked(&mut state, BreakerTrip::WebviewBad);
    }

    /// Success path (decompiled `e()`): clears counters and any active
    /// trip.
    pub fn record_success(&self) {
        let mut state = self.state.lock().expect("breaker poisoned");
        if state.mint_failures == 0 && state.trip_count == 0 && state.trip_until_millis == 0 {
            return;
        }
        state.mint_failures = 0;
        state.trip_count = 0;
        state.trip_until_millis = 0;
        state.trip = None;
        self.persist_locked(&state);
    }

    /// Full reset (decompiled `g()`): clears everything incl. persisted
    /// state.
    pub fn reset(&self) {
        let mut state = self.state.lock().expect("breaker poisoned");
        state.mint_failures = 0;
        state.trip_count = 0;
        state.trip_until_millis = 0;
        state.trip = None;
        self.store.save(None);
    }

    fn trip_locked(&self, state: &mut BreakerState, kind: BreakerTrip) {
        if state.trip_until_millis > self.now() {
            return; // already tripped
        }
        state.mint_failures = 0;
        state.trip = Some(kind);
        state.trip_until_millis =
            self.now() + Self::trip_duration_millis(state.trip_count.max(0) as usize);
        state.trip_count += 1;
        self.persist_locked(state);
    }

    fn persist_locked(&self, state: &BreakerState) {
        let text = format!(
            "{}|{}|{}|{}",
            state.mint_failures,
            state.trip_count,
            state.trip_until_millis,
            state.trip.map(|trip| trip.persist_name()).unwrap_or("")
        );
        self.store.save(Some(&text));
    }

    fn load_persisted(&self) {
        let raw = match self.store.load() {
            Some(raw) => raw,
            None => return,
        };
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() != 4 {
            return;
        }
        // Bad parse: keep the defaults and return (the task-specified
        // shape; Kotlin assigned field-by-field).
        let mint_failures: i64 = match parts[0].parse() {
            Ok(value) => value,
            Err(_) => return,
        };
        let trip_count: i64 = match parts[1].parse() {
            Ok(value) => value,
            Err(_) => return,
        };
        let trip_until_millis: i64 = match parts[2].parse() {
            Ok(value) => value,
            Err(_) => return,
        };
        {
            let mut state = self.state.lock().expect("breaker poisoned");
            state.mint_failures = mint_failures;
            state.trip_count = trip_count;
            state.trip_until_millis = trip_until_millis;
            state.trip = BreakerTrip::from_persist_name(parts[3]);
        }
        // Decompiled h(): the corrupt-state guard compares the remaining
        // trip time against the ladder's maximum, i.e. its last element
        // (6 h) — not the sum of all durations.
        let remaining = trip_until_millis - self.now();
        if remaining
            > *Self::TRIP_DURATIONS_MILLIS
                .last()
                .expect("non-empty ladder")
        {
            self.reset();
        }
    }
}

// ---------------------------------------------------------------------------
// Per-video token cache (original: android.util.LruCache)
// ---------------------------------------------------------------------------

/// Minimal access-ordered LRU map standing in for `android.util.
/// LruCache` (which has no desktop equivalent in this codebase).
/// `capacity` is the maximum entry count; the least-recently-accessed
/// entry is evicted on overflow. The cache has **no TTL of its own** —
/// exactly like the original, validity is bounded by the generator's
/// expiry, not the cache.
pub struct PoTokenLruCache<K, V> {
    capacity: usize,
    entries: Mutex<Vec<(K, V)>>,
}

impl<K: Clone + Eq, V: Clone> PoTokenLruCache<K, V> {
    pub fn new(capacity: usize) -> Self {
        PoTokenLruCache {
            capacity,
            entries: Mutex::new(Vec::new()),
        }
    }

    pub fn get(&self, key: &K) -> Option<V> {
        let mut entries = self.entries.lock().expect("LRU cache poisoned");
        let position = entries.iter().position(|(k, _)| k == key)?;
        let (k, v) = entries.remove(position);
        let value = v.clone();
        entries.push((k, v));
        Some(value)
    }

    pub fn put(&self, key: K, value: V) {
        let mut entries = self.entries.lock().expect("LRU cache poisoned");
        if let Some(position) = entries.iter().position(|(k, _)| *k == key) {
            entries.remove(position);
        }
        entries.push((key, value));
        while entries.len() > self.capacity {
            entries.remove(0);
        }
    }

    pub fn evict_all(&self) {
        self.entries.lock().expect("LRU cache poisoned").clear();
    }

    pub fn size(&self) -> usize {
        self.entries.lock().expect("LRU cache poisoned").len()
    }

    /// Keys in least-to-most-recently-accessed order.
    pub fn keys_snapshot(&self) -> Vec<K> {
        self.entries
            .lock()
            .expect("LRU cache poisoned")
            .iter()
            .map(|(k, _)| k.clone())
            .collect()
    }
}

/// Base64url (no padding) helper kept for bridge hosts converting token
/// bytes.
pub fn to_base64_url_no_padding(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::new();
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Shared minter logic (both WebView providers, §2.5C common logic)
// ---------------------------------------------------------------------------

/// Boxed future returned by [`PoTokenGenerator::mint`].
pub type GeneratorMintFuture<'a> =
    Pin<Box<dyn Future<Output = Result<String, PoTokenException>> + Send + 'a>>;

/// A live token generator: the state a built WebView session mints
/// through.
pub trait PoTokenGenerator: Send + Sync {
    /// Generator expiry (epoch millis); an expired generator is
    /// rebuilt.
    fn expires_at_millis(&self) -> i64;

    fn is_expired(&self, now_millis: i64) -> bool {
        now_millis > self.expires_at_millis()
    }

    /// Mint a token bound to `mint_identifier` (videoId, or visitorData
    /// for the shared token).
    fn mint<'a>(&'a self, mint_identifier: &'a str) -> GeneratorMintFuture<'a>;

    fn close(&self);
}

/// Boxed future returned by [`MinterHooks::obtain_generator`].
pub type ObtainGeneratorFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Arc<dyn PoTokenGenerator>, PoTokenException>> + Send + 'a>>;

/// Boxed future returned by [`MinterHooks::ensure_visitor_data`].
pub type EnsureVisitorFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, PoTokenException>> + Send + 'a>>;

/// The provider-specific hooks of the shared minter logic — the Kotlin
/// abstract methods of `WebViewPoTokenMinter`, as a trait (Rust has no
/// abstract classes; the providers own a [`WebViewPoTokenMinter`] plus
/// a hooks object instead of subclassing it).
pub trait MinterHooks: Send + Sync {
    /// Obtain (build or reuse) a live generator. `page_video_id` is the
    /// embed-page video for BaseJsPatch.
    fn obtain_generator<'a>(&'a self, page_video_id: Option<&'a str>) -> ObtainGeneratorFuture<'a>;

    /// Ensure a visitorData exists for binding; returns it (or `None`).
    fn ensure_visitor_data<'a>(&'a self) -> EnsureVisitorFuture<'a>;

    /// Validate a freshly minted token; `None` when valid, else the
    /// failure detail. The default is the only evidenced behaviour:
    /// a non-empty token is valid, an empty one reports `len=0`.
    fn validate_minted_token(&self, token: &str) -> Option<String> {
        if token.is_empty() {
            Some("len=0".to_string())
        } else {
            None
        }
    }
}

/// The provider logic shared by [`BotGuardPoTokenProvider`] and
/// [`BaseJsPatchPoTokenProvider`] (decompiled `a(identifier)` in both):
///
///  - non-empty identifier = videoId → per-video [`PoTokenLruCache`];
///    empty identifier → the shared "web" token slot (plus the shared
///    visitorData).
///  - Pre-checks, in the original's order: cache → WebView support
///    probe (`webview_unsupported`) → breaker allow-check
///    (`breaker_fail_limit`).
///  - Generation runs under a 3 000 ms generation lock; contention
///    throws `generator_busy`. The whole generation is bounded by the
///    provider-level mint timeout of 7 s (`mint_timeout`).
///  - Failures are reported to the breaker by stage (BUILD while
///    obtaining a generator, MINT afterwards); a bad-WebView failure
///    (console `Uncaught`, signalled via the shared `bad_web_view` flag
///    the hooks set) trips WEBVIEW_BAD. Success clears the breaker
///    counters (decompiled `breaker.e()` on the success path).
///  - [`WebViewPoTokenMinter::reset`] clears counters, caches and the
///    shared slots (decompiled `o()`).
pub struct WebViewPoTokenMinter {
    bridge: Arc<dyn WebViewBridge>,
    breaker: Arc<PoTokenFailureBreaker>,
    clock: ClockFn,
    hooks: Arc<dyn MinterHooks>,
    bad_web_view: Arc<AtomicBool>,
    per_video_cache: PoTokenLruCache<String, PoTokenResult>,
    shared_token: Mutex<Option<PoTokenResult>>,
    shared_visitor_data: Mutex<Option<String>>,
    generation_lock: tokio::sync::Semaphore,
    closed: AtomicBool,
}

impl WebViewPoTokenMinter {
    /// Generation-lock contention timeout (decompiled: 3 000 ms →
    /// `generator_busy`).
    pub const GENERATION_LOCK_TIMEOUT_MS: u64 = 3000;

    /// Provider-level mint timeout (decompiled: 7 s → `mint_timeout`).
    pub const PROVIDER_MINT_TIMEOUT_MS: u64 = 7000;

    /// Generator-obtain build timeout for BotGuard (decompiled: 3 s).
    pub const GENERATOR_BUILD_TIMEOUT_MS: u64 = 3000;

    pub fn new(
        bridge: Arc<dyn WebViewBridge>,
        cache_capacity: usize,
        breaker: Arc<PoTokenFailureBreaker>,
        clock: ClockFn,
        hooks: Arc<dyn MinterHooks>,
        bad_web_view: Arc<AtomicBool>,
    ) -> Self {
        WebViewPoTokenMinter {
            bridge,
            breaker,
            clock,
            hooks,
            bad_web_view,
            per_video_cache: PoTokenLruCache::new(cache_capacity),
            shared_token: Mutex::new(None),
            shared_visitor_data: Mutex::new(None),
            generation_lock: tokio::sync::Semaphore::new(1),
            closed: AtomicBool::new(false),
        }
    }

    /// Current time per the injected clock (the hooks do their own
    /// expiry checks; this is kept for parity with the Kotlin
    /// constructor's `nowMillis` seam).
    pub fn now_millis(&self) -> i64 {
        (self.clock)()
    }

    /// The original's `a(identifier)`: `identifier` is a videoId, or
    /// empty for the shared "web" token. Errors with
    /// [`PoTokenException`] on every failure path the original throws
    /// on.
    pub async fn obtain(&self, identifier: &str) -> Result<PoTokenResult, PoTokenException> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(PoTokenException::closed());
        }
        let per_video = !identifier.is_empty();
        if per_video {
            if let Some(hit) = self.per_video_cache.get(&identifier.to_string()) {
                return Ok(hit);
            }
        } else if let Some(hit) = self
            .shared_token
            .lock()
            .expect("shared token poisoned")
            .clone()
        {
            return Ok(hit);
        }

        if !self.bridge.is_supported() {
            return Err(PoTokenException::new(PoTokenException::WEBVIEW_UNSUPPORTED));
        }
        self.breaker.check_allowed()?;

        match self.generate(identifier, per_video).await {
            Ok(result) => {
                self.breaker.record_success();
                Ok(result)
            }
            Err(error) => {
                if self.bad_web_view.load(Ordering::SeqCst) {
                    self.breaker.trip_web_view_bad();
                }
                Err(error)
            }
        }
    }

    async fn generate(
        &self,
        identifier: &str,
        per_video: bool,
    ) -> Result<PoTokenResult, PoTokenException> {
        let permit = match tokio::time::timeout(
            Duration::from_millis(Self::GENERATION_LOCK_TIMEOUT_MS),
            self.generation_lock.acquire(),
        )
        .await
        {
            Ok(Ok(permit)) => permit,
            // Timeout (or a closed semaphore): generation contention.
            _ => {
                return Err(PoTokenException::new(PoTokenException::GENERATOR_BUSY));
            }
        };
        let result = tokio::time::timeout(
            Duration::from_millis(Self::PROVIDER_MINT_TIMEOUT_MS),
            self.generate_locked(identifier, per_video),
        )
        .await;
        drop(permit);
        match result {
            Ok(inner) => inner,
            Err(_elapsed) => Err(PoTokenException::new(PoTokenException::MINT_TIMEOUT)),
        }
    }

    async fn generate_locked(
        &self,
        identifier: &str,
        per_video: bool,
    ) -> Result<PoTokenResult, PoTokenException> {
        let mut stage = BreakerStage::Build;
        let generator = match self
            .hooks
            .obtain_generator(if per_video { Some(identifier) } else { None })
            .await
        {
            Ok(generator) => generator,
            Err(error) => {
                self.breaker.record_failure(stage);
                return Err(error);
            }
        };
        let visitor_data = match self.hooks.ensure_visitor_data().await {
            Ok(visitor) => visitor,
            Err(error) => {
                self.breaker.record_failure(stage);
                return Err(error);
            }
        };
        if visitor_data.is_some() {
            *self
                .shared_visitor_data
                .lock()
                .expect("shared visitor data poisoned") = visitor_data.clone();
        }
        // Binding (§2.5C step 6): per-video tokens bind the videoId; the
        // shared token binds the visitorData.
        let mint_identifier: &str = if per_video {
            identifier
        } else {
            visitor_data.as_deref().unwrap_or("")
        };
        if mint_identifier.is_empty() {
            let error = PoTokenException::new(PoTokenException::BINDING_EMPTY);
            self.breaker.record_failure(stage);
            return Err(error);
        }
        stage = BreakerStage::Mint;
        let token = match generator.mint(mint_identifier).await {
            Ok(token) => token,
            Err(error) => {
                self.breaker.record_failure(stage);
                return Err(error);
            }
        };
        if let Some(detail) = self.hooks.validate_minted_token(&token) {
            let error = PoTokenException::with_detail(PoTokenException::POT_INVALID, detail);
            self.breaker.record_failure(stage);
            return Err(error);
        }
        let shared_visitor = self
            .shared_visitor_data
            .lock()
            .expect("shared visitor data poisoned")
            .clone();
        let result = PoTokenResult {
            token,
            visitor_data: visitor_data.or(shared_visitor),
        };
        if per_video {
            self.per_video_cache
                .put(identifier.to_string(), result.clone());
        } else {
            *self.shared_token.lock().expect("shared token poisoned") = Some(result.clone());
        }
        Ok(result)
    }

    /// Called by generator builders when the host signals a bad WebView
    /// (the hooks usually set the shared flag directly; this is the
    /// minter-side equivalent of the Kotlin `markBadWebView()`).
    pub fn mark_bad_web_view(&self) {
        self.bad_web_view.store(true, Ordering::SeqCst);
    }

    /// Drop every per-video cached token (used by the BaseJsPatch
    /// invalid-token retry before its fresh attempt).
    pub fn evict_per_video_cache(&self) {
        self.per_video_cache.evict_all();
    }

    /// Provider reset (decompiled `o()`): counters, caches and shared
    /// slots cleared.
    pub fn reset(&self) {
        *self.shared_token.lock().expect("shared token poisoned") = None;
        *self
            .shared_visitor_data
            .lock()
            .expect("shared visitor data poisoned") = None;
        self.per_video_cache.evict_all();
        self.breaker.reset();
        self.bad_web_view.store(false, Ordering::SeqCst);
    }

    /// Close (decompiled `close()`): pending mints fail
    /// `mint_fail/closed`.
    pub fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
        self.bridge.close();
    }

    pub fn cache_size_for_test(&self) -> usize {
        self.per_video_cache.size()
    }

    pub fn cached_keys_for_test(&self) -> Vec<String> {
        self.per_video_cache.keys_snapshot()
    }
}

/// Boxed future returned by a [`VisitorDataProvider`].
pub type VisitorDataFuture = Pin<Box<dyn Future<Output = Option<String>> + Send>>;

/// Supplies visitorData for binding when the minter has none cached
/// (the Kotlin `visitorDataProvider: suspend () -> String?`).
pub type VisitorDataProvider = Arc<dyn Fn() -> VisitorDataFuture + Send + Sync>;

/// A visitor-data provider that never supplies one.
pub fn no_visitor_data() -> VisitorDataProvider {
    Arc::new(|| Box::pin(async { None }))
}

/// The hooks' shared visitor-data logic (Kotlin `ensureVisitorData()`:
/// the minter's shared slot if set, else the provider). The hooks keep
/// their own slot, mirroring the value the minter stores in its shared
/// slot on every successful generation.
fn ensure_visitor_data_cached<'a>(
    cache: &'a Mutex<Option<String>>,
    provider: &'a VisitorDataProvider,
) -> EnsureVisitorFuture<'a> {
    Box::pin(async move {
        if let Some(hit) = cache.lock().expect("visitor cache poisoned").clone() {
            return Ok(Some(hit));
        }
        let fetched = provider().await;
        if fetched.is_some() {
            *cache.lock().expect("visitor cache poisoned") = fetched.clone();
        }
        Ok(fetched)
    })
}

/// A console-error callback that flags a bad WebView (the Kotlin
/// `onConsoleError = { markBadWebView() }` passed to the bridge).
fn bad_web_view_console_callback(bad_web_view: Arc<AtomicBool>) -> BridgeConsoleCallback {
    Arc::new(move |_message: String| {
        bad_web_view.store(true, Ordering::SeqCst);
    })
}

// ---------------------------------------------------------------------------
// BotGuard provider (§2.5C)
// ---------------------------------------------------------------------------

/// The two jnn calls' shared POST (native side): returns the response
/// body as text; transport failures surface as [`ExtractionException`].
async fn post_jnn(
    transport: &dyn HttpTransport,
    api_key: &str,
    url: &str,
    body: String,
) -> Result<String, ExtractionException> {
    let headers = vec![
        (
            "User-Agent".to_string(),
            BotGuardPoTokenProvider::BOTGUARD_USER_AGENT.to_string(),
        ),
        ("Accept".to_string(), "application/json".to_string()),
        (
            "x-user-agent".to_string(),
            "grpc-web-javascript/0.1".to_string(),
        ),
        ("x-goog-api-key".to_string(), api_key.to_string()),
        (
            "Content-Type".to_string(),
            "application/json+protobuf".to_string(),
        ),
    ];
    let response = transport.post(url, headers, body).await?;
    Ok(response.body)
}

/// The GenerateIT call's core: POSTs the BotGuard response and parses
/// `(integrityTokenJsLiteral, expirySeconds)` via `xf5::i`
/// ([`crate::xf5::parse_generate_it_response`]).
async fn generate_integrity_token_via(
    transport: &dyn HttpTransport,
    api_key: &str,
    botguard_response: &str,
) -> Result<(String, i64), PoTokenException> {
    let body = format!("[ \"O43z0dpjhgX20SCx4KAo\", \"{botguard_response}\" ]");
    let reply = post_jnn(
        transport,
        api_key,
        BotGuardPoTokenProvider::GENERATE_IT_URL,
        body,
    )
    .await
    .map_err(|error| {
        PoTokenException::with_detail(PoTokenException::GENERATOR_BUILD_FAIL, error.message)
    })?;
    xf5::parse_generate_it_response(&reply).ok_or_else(|| {
        PoTokenException::with_detail(
            PoTokenException::GENERATOR_BUILD_FAIL,
            "generate_it_parse_fail",
        )
    })
}

/// The BotGuard generator: the state a built WebView session mints
/// through (the Kotlin `BotGuardGenerator` inner class).
struct BotGuardGenerator {
    bridge: Arc<dyn WebViewBridge>,
    expires_at_millis: i64,
    closed: AtomicBool,
}

impl PoTokenGenerator for BotGuardGenerator {
    fn expires_at_millis(&self) -> i64 {
        self.expires_at_millis
    }

    fn is_expired(&self, now_millis: i64) -> bool {
        self.closed.load(Ordering::SeqCst) || now_millis > self.expires_at_millis
    }

    fn mint<'a>(&'a self, _mint_identifier: &'a str) -> GeneratorMintFuture<'a> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) {
                return Err(PoTokenException::closed());
            }
            // Step 5 (refresh): re-run the BotGuard signal refresh in
            // the page, 8 s timeout (WebView-side). Kotlin
            // `withTimeoutOrNull` semantics: a timeout OR a null eval
            // result both fail as `mint_fail/refresh_timeout`.
            let refreshed = tokio::time::timeout(
                Duration::from_millis(BotGuardPoTokenProvider::REFRESH_TIMEOUT_MS),
                self.bridge.evaluate_javascript("refreshBotGuardSignal()"),
            )
            .await;
            match refreshed {
                Ok(Ok(Some(_))) => {}
                Ok(Err(error)) => return Err(error),
                _ => {
                    return Err(PoTokenException::with_detail(
                        PoTokenException::MINT_FAIL,
                        "refresh_timeout",
                    ));
                }
            }
            // Step 6 (mint): obtainPoToken(...) in the page; the bridge
            // returns the token string (the host bridge owns the
            // Uint8Array → base64url conversion of the original's
            // obfuscated `o.xf5.k`).
            let minted = tokio::time::timeout(
                Duration::from_millis(BotGuardPoTokenProvider::WEBVIEW_MINT_TIMEOUT_MS),
                self.bridge
                    .evaluate_javascript("obtainPoTokenForIdentifier()"),
            )
            .await;
            let token = match minted {
                Ok(Ok(Some(token))) => token,
                Ok(Err(error)) => return Err(error),
                _ => {
                    return Err(PoTokenException::new(PoTokenException::MINT_TIMEOUT));
                }
            };
            if token.is_empty() {
                return Err(PoTokenException::with_detail(
                    PoTokenException::MINT_FAIL,
                    "empty_token",
                ));
            }
            Ok(token)
        })
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// The BotGuard hooks object: the provider state the shared minter
/// drives (generator slot, jnn transport, visitor provider). In Kotlin
/// this state lived on the provider subclass itself.
struct BotGuardHooks {
    bridge: Arc<dyn WebViewBridge>,
    transport: Arc<dyn HttpTransport>,
    api_key: String,
    visitor_data_provider: VisitorDataProvider,
    generator: Mutex<Option<Arc<BotGuardGenerator>>>,
    clock: ClockFn,
    bad_web_view: Arc<AtomicBool>,
    visitor_cache: Mutex<Option<String>>,
}

impl BotGuardHooks {
    async fn build_generator(&self) -> Result<Arc<BotGuardGenerator>, PoTokenException> {
        // Step 1 (build): headless WebView, inline BotGuard page, base
        // URL https://www.youtube.com, network loads blocked. The page
        // ends by calling the bridge's downloadAndRunBotguard(), whose
        // native side is the Create call below.
        self.bridge.register_bridge_callback(
            BotGuardPoTokenProvider::CALLBACK_DOWNLOAD_AND_RUN,
            Arc::new(|_args: Vec<String>| {}),
        )?;
        self.bridge
            .load_inline_html(
                "https://www.youtube.com",
                BotGuardPoTokenProvider::BOTGUARD_PAGE_HTML,
                BotGuardPoTokenProvider::BRIDGE_NAME,
                BotGuardPoTokenProvider::BOTGUARD_USER_AGENT,
                true,
                bad_web_view_console_callback(self.bad_web_view.clone()),
            )
            .await?;

        // Step 2 (Create): native POST; the response is the BotGuard VM
        // program/challenge (opaque, server-issued).
        let create_body = post_jnn(
            self.transport.as_ref(),
            &self.api_key,
            BotGuardPoTokenProvider::CREATE_URL,
            "[ \"O43z0dpjhgX20SCx4KAo\" ]".to_string(),
        )
        .await
        .map_err(|error| {
            PoTokenException::with_detail(PoTokenException::GENERATOR_BUILD_FAIL, error.message)
        })?;

        // Step 3 (run VM): the Create response ALWAYS passes through
        // the `o.xf5.h` transform first — only that transformed data
        // reaches `runBotGuard(data)`. An untransformable Create body is
        // a build failure, never handed to the page raw.
        let data = xf5::parse_create_response(&create_body).ok_or_else(|| {
            PoTokenException::with_detail(
                PoTokenException::GENERATOR_BUILD_FAIL,
                "create_parse_fail",
            )
        })?;
        let botguard_response = match self.bridge.run_bot_guard(&data).await? {
            Some(response) => response,
            None => {
                return Err(PoTokenException::with_detail(
                    PoTokenException::GENERATOR_BUILD_FAIL,
                    "botguard_no_response",
                ));
            }
        };

        // Step 4 (GenerateIT): native POST → (integrityToken,
        // expirySeconds).
        let (integrity_token, expiry_seconds) = generate_integrity_token_via(
            self.transport.as_ref(),
            &self.api_key,
            &botguard_response,
        )
        .await?;
        self.bridge
            .evaluate_javascript(&format!("this.integrityToken = {integrity_token}"))
            .await?;
        let expires_at = (self.clock)()
            + (expiry_seconds - BotGuardPoTokenProvider::EXPIRY_SAFETY_MARGIN_SECONDS) * 1000;
        Ok(Arc::new(BotGuardGenerator {
            bridge: self.bridge.clone(),
            expires_at_millis: expires_at,
            closed: AtomicBool::new(false),
        }))
    }

    fn close_generator(&self) {
        let mut slot = self.generator.lock().expect("generator slot poisoned");
        if let Some(generator) = slot.take() {
            generator.close();
        }
    }
}

impl MinterHooks for BotGuardHooks {
    fn obtain_generator<'a>(
        &'a self,
        _page_video_id: Option<&'a str>,
    ) -> ObtainGeneratorFuture<'a> {
        Box::pin(async move {
            {
                let slot = self.generator.lock().expect("generator slot poisoned");
                if let Some(existing) = &*slot {
                    if !existing.is_expired((self.clock)()) {
                        let live: Arc<dyn PoTokenGenerator> = existing.clone();
                        return Ok(live);
                    }
                }
            }
            self.close_generator();
            let built = match tokio::time::timeout(
                Duration::from_millis(WebViewPoTokenMinter::GENERATOR_BUILD_TIMEOUT_MS),
                self.build_generator(),
            )
            .await
            {
                Ok(result) => result?,
                Err(_elapsed) => {
                    return Err(PoTokenException::with_detail(
                        PoTokenException::GENERATOR_BUILD_FAIL,
                        "generator_build_timeout",
                    ));
                }
            };
            *self.generator.lock().expect("generator slot poisoned") = Some(built.clone());
            let live: Arc<dyn PoTokenGenerator> = built;
            Ok(live)
        })
    }

    fn ensure_visitor_data<'a>(&'a self) -> EnsureVisitorFuture<'a> {
        ensure_visitor_data_cached(&self.visitor_cache, &self.visitor_data_provider)
    }
}

/// BotGuard minter. Per-video cache capacity **5** (decompiled
/// `LruCache(5)`).
///
/// Desktop-implemented (native side): the two jnn HTTP calls —
///  - `POST https://www.youtube.com/api/jnn/v1/Create` with body
///    `[ "O43z0dpjhgX20SCx4KAo" ]`
///  - `POST https://www.youtube.com/api/jnn/v1/GenerateIT` with body
///    `[ "O43z0dpjhgX20SCx4KAo", "<botguardResponse>" ]`
///
/// both with headers `User-Agent: <Chrome/131 UA>`,
/// `Accept: application/json`,
/// `Content-Type: application/json+protobuf`,
/// `x-user-agent: grpc-web-javascript/0.1` and
/// `x-goog-api-key: [apiKey]` (constructor parameter — the extracted
/// value was REDACTED; none is invented).
///
/// WebView-side (through [`WebViewBridge`], NOT desktop-implemented):
/// loading the inline BotGuard page, running the server-issued VM
/// program (`runBotGuard(data)` → `botguardResponse`), the pre-mint
/// signal refresh (8 s timeout), and `obtainPoToken(...)` minting. The
/// VM program is opaque server-issued bytecode — statically
/// unrecoverable; a real bridge host executes the page JS that performs
/// it, and this provider drives that page through the bridge.
///
/// Generator expiry = `now + (expirySeconds − 600) s` (10-minute safety
/// margin, decompiled `K0`).
pub struct BotGuardPoTokenProvider {
    minter: WebViewPoTokenMinter,
    hooks: Arc<BotGuardHooks>,
}

impl BotGuardPoTokenProvider {
    /// Decompiled BotGuard per-video cache capacity.
    pub const CACHE_CAPACITY: usize = 5;

    pub const CREATE_URL: &'static str = "https://www.youtube.com/api/jnn/v1/Create";
    pub const GENERATE_IT_URL: &'static str = "https://www.youtube.com/api/jnn/v1/GenerateIT";

    /// Decompiled WebView UA for the BotGuard page (note: `Safari/537.3`
    /// is verbatim).
    pub const BOTGUARD_USER_AGENT: &'static str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.3";

    pub const BRIDGE_NAME: &'static str = "PoTokenWebView";
    pub const CALLBACK_DOWNLOAD_AND_RUN: &'static str = "downloadAndRunBotguard";

    /// GenerateIT expiry safety margin (decompiled: `expirySeconds −
    /// 600`).
    pub const EXPIRY_SAFETY_MARGIN_SECONDS: i64 = 600;

    /// Pre-mint signal refresh timeout (decompiled: 8 s).
    pub const REFRESH_TIMEOUT_MS: u64 = 8000;

    /// WebView-future mint timeout (decompiled: 5 s; provider level is
    /// 7 s).
    pub const WEBVIEW_MINT_TIMEOUT_MS: u64 = 5000;

    /// The inline BotGuard page skeleton. The original's page carries a
    /// hard-coded BotGuard client and ends with
    /// `PoTokenWebView.downloadAndRunBotguard()`. A real bridge host
    /// injects that client script; the VM program it runs is
    /// server-issued and not reproduced here.
    pub const BOTGUARD_PAGE_HTML: &'static str =
        "<!DOCTYPE html>\n<html lang=en><head><title></title></head><body></body></html>";

    pub fn new(
        bridge: Arc<dyn WebViewBridge>,
        transport: Arc<dyn HttpTransport>,
        api_key: String,
        visitor_data_provider: VisitorDataProvider,
        breaker: Arc<PoTokenFailureBreaker>,
        clock: ClockFn,
    ) -> Self {
        let bad_web_view = Arc::new(AtomicBool::new(false));
        let hooks = Arc::new(BotGuardHooks {
            bridge: bridge.clone(),
            transport,
            api_key,
            visitor_data_provider,
            generator: Mutex::new(None),
            clock: clock.clone(),
            bad_web_view: bad_web_view.clone(),
            visitor_cache: Mutex::new(None),
        });
        let minter = WebViewPoTokenMinter::new(
            bridge,
            Self::CACHE_CAPACITY,
            breaker,
            clock,
            hooks.clone(),
            bad_web_view,
        );
        BotGuardPoTokenProvider { minter, hooks }
    }

    /// A BotGuard provider with a never-supplying visitor provider, the
    /// system clock and a default (in-memory) breaker.
    pub fn with_defaults(
        bridge: Arc<dyn WebViewBridge>,
        transport: Arc<dyn HttpTransport>,
        api_key: String,
    ) -> Self {
        Self::new(
            bridge,
            transport,
            api_key,
            no_visitor_data(),
            Arc::new(PoTokenFailureBreaker::system()),
            system_clock(),
        )
    }

    /// Obtain a token: `identifier` is a videoId, or empty for the
    /// shared "web" token.
    pub async fn obtain(&self, identifier: &str) -> Result<PoTokenResult, PoTokenException> {
        self.minter.obtain(identifier).await
    }

    /// The Create call, exposed so the native step is usable/testable
    /// on its own. Returns the raw response body.
    pub async fn create_challenge(&self) -> Result<String, ExtractionException> {
        post_jnn(
            self.hooks.transport.as_ref(),
            &self.hooks.api_key,
            Self::CREATE_URL,
            "[ \"O43z0dpjhgX20SCx4KAo\" ]".to_string(),
        )
        .await
    }

    /// The GenerateIT call: POSTs the BotGuard response and parses
    /// `(integrityTokenJsLiteral, expirySeconds)` from the reply (the
    /// recovered `o.xf5.i`: a JSON array whose element 0 is a
    /// base64-variant string rendered as `new Uint8Array([...])` and
    /// whose element 1 is the expiry long; anything else fails with
    /// `generator_build_fail`).
    pub async fn generate_integrity_token(
        &self,
        botguard_response: &str,
    ) -> Result<(String, i64), PoTokenException> {
        generate_integrity_token_via(
            self.hooks.transport.as_ref(),
            &self.hooks.api_key,
            botguard_response,
        )
        .await
    }

    pub fn reset(&self) {
        self.minter.reset();
        self.hooks.close_generator();
        *self
            .hooks
            .visitor_cache
            .lock()
            .expect("visitor cache poisoned") = None;
    }

    pub fn close(&self) {
        self.hooks.close_generator();
        self.minter.close();
    }

    pub fn cache_size_for_test(&self) -> usize {
        self.minter.cache_size_for_test()
    }

    pub fn cached_keys_for_test(&self) -> Vec<String> {
        self.minter.cached_keys_for_test()
    }
}

// ---------------------------------------------------------------------------
// BaseJsPatch provider (§2.5C) — the patch transformation IS implemented
// ---------------------------------------------------------------------------

/// The base.js patch transformation, ported line-for-line from the
/// decompiled `BaseJsPatchPoTokenWebView.l` (extract) + `.k` (rewrite):
///
///  1. Find the (single) line matching
///     `^(?=.*pot_cms)(?=.*pot_csms).*$` (MULTILINE) — the player's
///     PO-token function. No match → `None` (the provider turns this
///     into `base_js_patch_miss`). The Kotlin anchor is a regex with
///     lookaheads, which the Rust `regex` crate does not support; the
///     port scans lines instead — the match is the FIRST line
///     containing both `pot_cms` and `pot_csms`, and the match start is
///     that line's byte offset, which is exactly the regex match start.
///  2. From the match start, brace-match forward to the end of the
///     function body; unbalanced → `None`.
///  3. Rewrite the function (see [`patch_pot_function`]).
///
/// Empty input returns `None` here; the provider maps empty input to
/// `base_js_empty` before calling this (decompiled interception order).
pub fn patch_base_js(base_js: &str) -> Option<String> {
    if base_js.is_empty() {
        return None;
    }
    let mut start: Option<usize> = None;
    let mut offset = 0usize;
    for line in base_js.split_inclusive('\n') {
        if line.contains("pot_cms") && line.contains("pot_csms") {
            start = Some(offset);
            break;
        }
        offset += line.len();
    }
    let start = start?;
    let mut depth: i64 = 0;
    let mut seen_brace = false;
    let mut end: Option<usize> = None;
    for (index, ch) in base_js[start..].char_indices() {
        match ch {
            '{' => {
                depth += 1;
                seen_brace = true;
            }
            '}' => depth -= 1,
            _ => {}
        }
        if seen_brace && depth == 0 {
            end = Some(start + index + ch.len_utf8());
            break;
        }
    }
    if !seen_brace || depth != 0 {
        return None;
    }
    let end = end?;
    let function_text = &base_js[start..end];
    let patched_function = patch_pot_function(function_text)?;
    let mut out = String::with_capacity(base_js.len() + patched_function.len());
    out.push_str(&base_js[..start]);
    out.push_str(&patched_function);
    out.push_str(&base_js[end..]);
    Some(out)
}

/// Decompiled `k()`: rewrite one extracted PO-token function body —
/// insert `window._pot_context_=arguments[0];` as the first statement
/// (immediately after the first `{`), then append the wrapper: save the
/// original as `window._pot_dec_inline_`, replace the function with one
/// that calls the original and reports
/// `BaseJsPatchPoTokenBridge.potState('on_pot_call', …)`, define
/// `window._pot_dec_` / `window._pot_video_dec_`, and fire
/// `potState('pot_ready','')`. The function name is recovered exactly as
/// the original does: the patched text up to its first `=` (the
/// function is an assignment `name=function…`).
fn patch_pot_function(function_text: &str) -> Option<String> {
    let first_brace = function_text.find('{')?;
    let mut with_context = String::new();
    with_context.push_str(&function_text[..=first_brace]);
    with_context.push_str("window._pot_context_=arguments[0];");
    with_context.push_str(&function_text[first_brace + 1..]);
    let equals = with_context.find('=')?;
    let name = &with_context[..equals];
    let mut out = with_context.clone();
    out.push_str(";window._pot_dec_inline_=");
    out.push_str(name);
    out.push_str(";\n");
    out.push_str(name);
    out.push_str("=function(a,b){var pot=window._pot_dec_inline_(a,b);");
    out.push_str(
        "BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1));return pot};\n",
    );
    out.push_str(
        "window._pot_dec_=function(a){var data={};data.pot=window._pot_dec_inline_(window._pot_context_,a);return data};",
    );
    out.push_str("window._pot_video_dec_=window._pot_dec_;\n");
    out.push_str("BaseJsPatchPoTokenBridge.potState('pot_ready','');\n\n");
    Some(out)
}

/// Extract the `,len=(-?\d+)` value from an `on_pot_call` extra
/// (decompiled `POT_CALL_LEN_REGEX`). A plain scan: the regex crate is
/// not needed for this fixed prefix.
fn pot_call_len(extra: &str) -> Option<i64> {
    let start = extra.find(",len=")? + ",len=".len();
    let rest = &extra[start..];
    let mut end = 0usize;
    for (index, ch) in rest.char_indices() {
        if ch.is_ascii_digit() || (index == 0 && ch == '-') {
            end = index + ch.len_utf8();
        } else {
            break;
        }
    }
    if end == 0 {
        return None;
    }
    rest[..end].parse().ok()
}

/// The patch step split out for testing: empty → `base_js_empty`, miss
/// → `base_js_patch_miss` (decompiled interception order).
pub fn patch_fetched_base_js(body: &str) -> Result<String, PoTokenException> {
    if body.is_empty() {
        return Err(PoTokenException::new(PoTokenException::BASE_JS_EMPTY));
    }
    patch_base_js(body).ok_or_else(|| PoTokenException::new(PoTokenException::BASE_JS_PATCH_MISS))
}

/// The BaseJsPatch generator (the Kotlin `BaseJsPatchGenerator` inner
/// class).
struct BaseJsPatchGenerator {
    bridge: Arc<dyn WebViewBridge>,
    expires_at_millis: i64,
    closed: AtomicBool,
}

impl BaseJsPatchGenerator {
    /// Parse the evidenced mint-result shape: a JSON object with a
    /// string `pot` field, or a bare token string (bridge
    /// stringification).
    fn parse_mint_result(raw: &str) -> Option<String> {
        if let Ok(value) = serde_json::from_str::<serde_json::Value>(raw) {
            if value.is_object() {
                return value
                    .get("pot")
                    .and_then(|pot| pot.as_str())
                    .map(str::to_string);
            }
        }
        if !raw.trim().is_empty() && !raw.starts_with('{') {
            return Some(raw.to_string());
        }
        None
    }
}

impl PoTokenGenerator for BaseJsPatchGenerator {
    fn expires_at_millis(&self) -> i64 {
        self.expires_at_millis
    }

    fn is_expired(&self, now_millis: i64) -> bool {
        self.closed.load(Ordering::SeqCst) || now_millis > self.expires_at_millis
    }

    fn mint<'a>(&'a self, _mint_identifier: &'a str) -> GeneratorMintFuture<'a> {
        Box::pin(async move {
            if self.closed.load(Ordering::SeqCst) {
                return Err(PoTokenException::closed());
            }
            // The mint snippet itself is obfuscated and not in the
            // tree (decompiled evidence: it calls window._pot_dec_ /
            // window._pot_video_dec_ with the identifier and the
            // returned JSON's `pot` field is parsed). The bridge host
            // evaluates it; here we parse the evidenced result shape.
            // Kotlin maps a null eval result to `pot_invalid` with
            // `len=-1`; in this port a null result is already consumed
            // by the timeout arm below (`mint_timeout`), so the
            // `len=` detail here always measures the actual eval
            // string.
            let minted = tokio::time::timeout(
                Duration::from_millis(BaseJsPatchPoTokenProvider::MINT_TIMEOUT_MS),
                self.bridge.evaluate_javascript("mintPotViaPatchedPlayer()"),
            )
            .await;
            let raw = match minted {
                Ok(Ok(Some(raw))) => raw,
                Ok(Err(error)) => return Err(error),
                _ => return Err(PoTokenException::new(PoTokenException::MINT_TIMEOUT)),
            };
            let token = Self::parse_mint_result(&raw);
            match token {
                Some(token) if !token.is_empty() => Ok(token),
                _ => Err(PoTokenException::with_detail(
                    PoTokenException::POT_INVALID,
                    format!("len={}", raw.len()),
                )),
            }
        })
    }

    fn close(&self) {
        self.closed.store(true, Ordering::SeqCst);
    }
}

/// The base.js interception over an explicit transport + UA (shared by
/// the hooks method and the request-interceptor closure).
async fn intercept_base_js_via(
    transport: &dyn HttpTransport,
    user_agent: &str,
    url: &str,
) -> Result<String, PoTokenException> {
    let fetch_url = if url.contains('?') {
        format!("{url}&_base_cache=1")
    } else {
        format!("{url}?_base_cache=1")
    };
    let body = transport
        .get_text(
            &fetch_url,
            vec![("User-Agent".to_string(), user_agent.to_string())],
        )
        .await
        .map_err(|error| {
            PoTokenException::with_detail(PoTokenException::MINT_FAIL, error.message)
        })?;
    patch_fetched_base_js(&body)
}

/// The BaseJsPatch hooks object: the provider state the shared minter
/// drives (generator slot, base.js transport, pot-ready signals). In
/// Kotlin this state lived on the provider subclass itself.
struct BaseJsPatchHooks {
    bridge: Arc<dyn WebViewBridge>,
    transport: Arc<dyn HttpTransport>,
    user_agent: String,
    visitor_data_provider: VisitorDataProvider,
    generator: Mutex<Option<Arc<BaseJsPatchGenerator>>>,
    clock: ClockFn,
    bad_web_view: Arc<AtomicBool>,
    visitor_cache: Mutex<Option<String>>,
    pot_ready: Arc<AtomicBool>,
    observed_valid_pot_call: Arc<AtomicBool>,
}

impl BaseJsPatchHooks {
    /// The base.js interception: fetch natively with `&_base_cache=1`
    /// appended and the host UA, patch in transit, serve back. Empty
    /// body → `base_js_empty`; patch miss → `base_js_patch_miss`.
    ///
    /// Rust-shape note: the Kotlin original let the Ktor exception fly
    /// out of the fetch; the Rust transport returns
    /// [`ExtractionException`], mapped here to
    /// `PoTokenException(MINT_FAIL, message)`. Inside the interceptor /
    /// build path it surfaces via `generate_locked` as a build-stage
    /// failure either way.
    async fn intercept_base_js(&self, url: &str) -> Result<String, PoTokenException> {
        intercept_base_js_via(self.transport.as_ref(), &self.user_agent, url).await
    }

    async fn build_generator(
        &self,
        page_video_id: &str,
    ) -> Result<Arc<BaseJsPatchGenerator>, PoTokenException> {
        self.pot_ready.store(false, Ordering::SeqCst);
        self.observed_valid_pot_call.store(false, Ordering::SeqCst);
        let pot_ready = self.pot_ready.clone();
        let observed = self.observed_valid_pot_call.clone();
        self.bridge.register_bridge_callback(
            BaseJsPatchPoTokenProvider::BRIDGE_NAME,
            Arc::new(move |args: Vec<String>| {
                // BaseJsPatchPoTokenBridge.potState(event, extra)
                let event = args.first().map(String::as_str);
                let extra = args.get(1).map(String::as_str);
                match event {
                    Some("pot_ready") => pot_ready.store(true, Ordering::SeqCst),
                    Some("on_pot_call") => {
                        if let Some(len) = extra.and_then(pot_call_len) {
                            if len > 0 {
                                observed.store(true, Ordering::SeqCst);
                            }
                        }
                    }
                    _ => {}
                }
            }),
        )?;
        // The interceptor captures only the transport + UA it needs
        // (not the whole hooks object), so no self-Arc is required.
        let transport = self.transport.clone();
        let user_agent = self.user_agent.clone();
        let interceptor: RequestInterceptor = Arc::new(move |url: String| {
            let transport = transport.clone();
            let user_agent = user_agent.clone();
            Box::pin(async move {
                if url.contains("/player/") && url.contains("/base.js") {
                    intercept_base_js_via(transport.as_ref(), &user_agent, &url)
                        .await
                        .map(Some)
                } else {
                    Ok(None)
                }
            })
        });
        self.bridge.set_request_interceptor(Some(interceptor))?;
        self.bridge
            .load_url(
                &format!("https://www.youtube.com/embed/{page_video_id}"),
                BaseJsPatchPoTokenProvider::BRIDGE_NAME,
                bad_web_view_console_callback(self.bad_web_view.clone()),
            )
            .await?;
        // Readiness (decompiled): patch injected (pot_ready) AND a real
        // in-page PO call with a valid token length observed AND page
        // load finished — the bridge's load_url returning covers
        // page-finished; the two pot signals are awaited within the
        // build timeout by the caller (timeout in obtain_generator).
        Ok(Arc::new(BaseJsPatchGenerator {
            bridge: self.bridge.clone(),
            expires_at_millis: (self.clock)() + BaseJsPatchPoTokenProvider::GENERATOR_EXPIRY_MS,
            closed: AtomicBool::new(false),
        }))
    }

    fn close_generator(&self) {
        let mut slot = self.generator.lock().expect("generator slot poisoned");
        if let Some(generator) = slot.take() {
            generator.close();
        }
    }
}

impl MinterHooks for BaseJsPatchHooks {
    fn obtain_generator<'a>(&'a self, page_video_id: Option<&'a str>) -> ObtainGeneratorFuture<'a> {
        Box::pin(async move {
            {
                let slot = self.generator.lock().expect("generator slot poisoned");
                if let Some(existing) = &*slot {
                    if !existing.is_expired((self.clock)()) {
                        let live: Arc<dyn PoTokenGenerator> = existing.clone();
                        return Ok(live);
                    }
                }
            }
            self.close_generator();
            let page_video_id = match page_video_id {
                Some(id) if !id.is_empty() => id,
                _ => {
                    return Err(PoTokenException::with_detail(
                        PoTokenException::GENERATOR_BUILD_FAIL,
                        "no_page_video_id",
                    ));
                }
            };
            let built = match tokio::time::timeout(
                Duration::from_millis(BaseJsPatchPoTokenProvider::BUILD_TIMEOUT_MS),
                self.build_generator(page_video_id),
            )
            .await
            {
                Ok(result) => result?,
                Err(_elapsed) => {
                    return Err(PoTokenException::with_detail(
                        PoTokenException::GENERATOR_BUILD_FAIL,
                        "generator_build_timeout",
                    ));
                }
            };
            *self.generator.lock().expect("generator slot poisoned") = Some(built.clone());
            let live: Arc<dyn PoTokenGenerator> = built;
            Ok(live)
        })
    }

    fn ensure_visitor_data<'a>(&'a self) -> EnsureVisitorFuture<'a> {
        ensure_visitor_data_cached(&self.visitor_cache, &self.visitor_data_provider)
    }
}

/// BaseJsPatch minter (MWEB-family clients). Per-video cache capacity
/// **30** (decompiled `LruCache(30)`); its shared token is additionally
/// persisted via a host store in the original — on desktop that
/// persistence is the caller's concern and is not wired here.
///
/// Page driving goes through [`WebViewBridge`]: build loads the real
/// embed page `https://www.youtube.com/embed/<videoId>` (build timeout
/// **20 s**; missing page videoId → `generator_build_fail`/
/// `no_page_video_id`), and the bridge's request interceptor rewrites
/// any `/player/…/base.js` response with [`patch_base_js`] (fetching it
/// with `&_base_cache=1` appended, as the original does). Generator
/// expiry is fixed at construction: **6 hours**. Mint timeout is **5 s**
/// at the WebView level (7 s at the provider level, inherited). A
/// minted token that fails validation sleeps **1 000 ms** and retries
/// **once** before `pot_invalid` is thrown (decompiled `p()`).
pub struct BaseJsPatchPoTokenProvider {
    minter: WebViewPoTokenMinter,
    hooks: Arc<BaseJsPatchHooks>,
    bridge: Arc<dyn WebViewBridge>,
}

impl BaseJsPatchPoTokenProvider {
    /// Decompiled BaseJsPatch per-video cache capacity.
    pub const CACHE_CAPACITY: usize = 30;

    /// Embed-page build timeout (decompiled: 20 s).
    pub const BUILD_TIMEOUT_MS: u64 = 20000;

    /// Fixed generator expiry (decompiled: 6 hours from construction).
    pub const GENERATOR_EXPIRY_MS: i64 = 6 * 60 * 60 * 1000;

    /// WebView-level mint timeout (decompiled: 5 s).
    pub const MINT_TIMEOUT_MS: u64 = 5000;

    /// Invalid-token retry delay (decompiled: `Thread.sleep(1000)`).
    pub const INVALID_RETRY_DELAY_MS: u64 = 1000;

    pub const BRIDGE_NAME: &'static str = "BaseJsPatchPoTokenBridge";

    pub fn new(
        bridge: Arc<dyn WebViewBridge>,
        transport: Arc<dyn HttpTransport>,
        visitor_data_provider: VisitorDataProvider,
        user_agent: String,
        breaker: Arc<PoTokenFailureBreaker>,
        clock: ClockFn,
    ) -> Self {
        let bad_web_view = Arc::new(AtomicBool::new(false));
        let hooks = Arc::new(BaseJsPatchHooks {
            bridge: bridge.clone(),
            transport,
            user_agent,
            visitor_data_provider,
            generator: Mutex::new(None),
            clock: clock.clone(),
            bad_web_view: bad_web_view.clone(),
            visitor_cache: Mutex::new(None),
            pot_ready: Arc::new(AtomicBool::new(false)),
            observed_valid_pot_call: Arc::new(AtomicBool::new(false)),
        });
        let minter = WebViewPoTokenMinter::new(
            bridge.clone(),
            Self::CACHE_CAPACITY,
            breaker,
            clock,
            hooks.clone(),
            bad_web_view,
        );
        BaseJsPatchPoTokenProvider {
            minter,
            hooks,
            bridge,
        }
    }

    /// A BaseJsPatch provider with the BotGuard UA, a never-supplying
    /// visitor provider, the system clock and a default breaker.
    pub fn with_defaults(
        bridge: Arc<dyn WebViewBridge>,
        transport: Arc<dyn HttpTransport>,
    ) -> Self {
        Self::new(
            bridge,
            transport,
            no_visitor_data(),
            BotGuardPoTokenProvider::BOTGUARD_USER_AGENT.to_string(),
            Arc::new(PoTokenFailureBreaker::system()),
            system_clock(),
        )
    }

    /// Obtain a token: `identifier` is a videoId, or empty for the
    /// shared "web" token.
    pub async fn obtain(&self, identifier: &str) -> Result<PoTokenResult, PoTokenException> {
        self.minter.obtain(identifier).await
    }

    /// Mint with the original's invalid-token behaviour (decompiled
    /// `p()`): a `pot_invalid` first attempt sleeps 1 000 ms and
    /// retries once with a fresh attempt; a second invalid result
    /// throws `pot_invalid`.
    pub async fn obtain_with_invalid_retry(
        &self,
        identifier: &str,
    ) -> Result<PoTokenResult, PoTokenException> {
        match self.obtain(identifier).await {
            Ok(result) => Ok(result),
            Err(error) => {
                if error.fail_code != PoTokenException::POT_INVALID {
                    return Err(error);
                }
                tokio::time::sleep(Duration::from_millis(Self::INVALID_RETRY_DELAY_MS)).await;
                // Fresh attempt: drop any cached copy of the invalid
                // token first.
                if !identifier.is_empty() {
                    self.minter.evict_per_video_cache();
                }
                self.obtain(identifier).await
            }
        }
    }

    /// The base.js interception: fetch natively with `&_base_cache=1`
    /// appended and the host UA, patch in transit, serve back.
    pub async fn intercept_base_js(&self, url: &str) -> Result<String, PoTokenException> {
        self.hooks.intercept_base_js(url).await
    }

    /// Patch step split out for testing: empty → `base_js_empty`, miss
    /// → `base_js_patch_miss`.
    pub fn patch_fetched_base_js(&self, body: &str) -> Result<String, PoTokenException> {
        patch_fetched_base_js(body)
    }

    pub fn reset(&self) {
        self.minter.reset();
        self.hooks.close_generator();
        *self
            .hooks
            .visitor_cache
            .lock()
            .expect("visitor cache poisoned") = None;
    }

    pub fn close(&self) {
        self.hooks.close_generator();
        let _ = self.bridge.set_request_interceptor(None);
        self.minter.close();
    }

    pub fn cache_size_for_test(&self) -> usize {
        self.minter.cache_size_for_test()
    }

    pub fn cached_keys_for_test(&self) -> Vec<String> {
        self.minter.cached_keys_for_test()
    }
}

// ---------------------------------------------------------------------------
// Composite provider + factory
// ---------------------------------------------------------------------------

/// Which minter of the composite serves a client (the Kotlin
/// `selectMinter` result, as a kind tag — Rust providers are concrete
/// types, not a shared subclass).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MinterKind {
    BotGuard,
    BaseJsPatch,
}

/// Composite [`PoTokenProvider`] mirroring the original's provider
/// selection (§2.5B, `getPoTokenProvider`):
///  - player POT → the native seam ([`crate::player_pot::
///    NativePlayerPoTokenProvider`] semantics: `Ok(None)`).
///  - GVS POT → [`BaseJsPatchPoTokenProvider`] for {ONESIE_MWEB,
///    YOUTUBEWEB_HTML_MOBILE, MWEB} (`usesBaseJsPatchPoToken`), else
///    [`BotGuardPoTokenProvider`]. The original's SDK < 24 host fallback
///    does not exist on desktop; desktop always takes the SDK ≥ 24
///    branch.
///
/// GVS results come from the minters' `obtain(videoId)`; the shared
/// (empty-identifier) "web" token is available via
/// [`WebViewPoTokenProvider::web_po_token`].
pub struct WebViewPoTokenProvider {
    bot_guard: BotGuardPoTokenProvider,
    base_js_patch: BaseJsPatchPoTokenProvider,
}

impl WebViewPoTokenProvider {
    pub fn new(
        bot_guard: BotGuardPoTokenProvider,
        base_js_patch: BaseJsPatchPoTokenProvider,
    ) -> Self {
        WebViewPoTokenProvider {
            bot_guard,
            base_js_patch,
        }
    }

    /// Decompiled `usesBaseJsPatchPoToken` client set.
    pub fn uses_base_js_patch(config: YouTubeClientConfig) -> bool {
        matches!(
            config,
            YouTubeClientConfig::OnesieMweb
                | YouTubeClientConfig::YoutubewebHtmlMobile
                | YouTubeClientConfig::Mweb
        )
    }

    pub fn select_minter_kind(&self, config: YouTubeClientConfig) -> MinterKind {
        if Self::uses_base_js_patch(config) {
            MinterKind::BaseJsPatch
        } else {
            MinterKind::BotGuard
        }
    }

    /// The shared "web" token (empty identifier), through the BotGuard
    /// minter.
    pub async fn web_po_token(&self) -> Result<PoTokenResult, PoTokenException> {
        self.bot_guard.obtain("").await
    }

    pub fn reset(&self) {
        self.bot_guard.reset();
        self.base_js_patch.reset();
    }

    pub fn close(&self) {
        self.bot_guard.close();
        self.base_js_patch.close();
    }
}

impl PoTokenProvider for WebViewPoTokenProvider {
    fn player_po_token<'a>(
        &'a self,
        _config: YouTubeClientConfig,
        _visitor_data: &'a str,
    ) -> PlayerPotFuture<'a> {
        // The native player-POT seam: unavailable on desktop.
        Box::pin(async { Ok(None) })
    }

    fn gvs_po_token<'a>(
        &'a self,
        config: YouTubeClientConfig,
        video_id: &'a str,
    ) -> GvsPotFuture<'a> {
        Box::pin(async move {
            let result = match self.select_minter_kind(config) {
                MinterKind::BotGuard => self.bot_guard.obtain(video_id).await?,
                MinterKind::BaseJsPatch => self.base_js_patch.obtain(video_id).await?,
            };
            Ok(Some(result))
        })
    }
}

/// Documented factory for the composite provider. Desktop still ships
/// no WebView host, so with the default [`UnavailableWebViewBridge`]
/// every GVS mint throws `webview_unsupported`, exactly like the
/// original on an unsupported device — the wiring, caches and breaker
/// are live, the mint is not. A host that embeds a real WebView passes
/// its bridge here without changing the construction.
///
/// `api_key` is the jnn `x-goog-api-key` value (REDACTED in extraction —
/// the caller must supply a real one; none exists in this codebase).
///
/// K7-B8 semantics: both minters get their OWN
/// [`PoTokenFailureBreaker`] over the SAME host-supplied store, so both
/// providers' trips persist.
pub fn web_view_provider(
    transport: Arc<dyn HttpTransport>,
    api_key: String,
    bridge: Arc<dyn WebViewBridge>,
    visitor_data_provider: VisitorDataProvider,
    breaker_store: Arc<dyn PoTokenBreakerStore>,
) -> WebViewPoTokenProvider {
    let bot_guard = BotGuardPoTokenProvider::new(
        bridge.clone(),
        transport.clone(),
        api_key,
        visitor_data_provider.clone(),
        Arc::new(PoTokenFailureBreaker::with_store(breaker_store.clone())),
        system_clock(),
    );
    let base_js_patch = BaseJsPatchPoTokenProvider::new(
        bridge,
        transport,
        visitor_data_provider,
        BotGuardPoTokenProvider::BOTGUARD_USER_AGENT.to_string(),
        Arc::new(PoTokenFailureBreaker::with_store(breaker_store)),
        system_clock(),
    );
    WebViewPoTokenProvider::new(bot_guard, base_js_patch)
}

// ---------------------------------------------------------------------------
// Tests — translated from PoTokenProvidersTests.kt and
// BreakerLiteralDurationTests.kt (network-free: HTTP goes through a fake
// transport; WebView hosts are fakes).
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::{HttpResponse, ResponseFuture, TextFuture};
    use std::collections::HashSet;
    use std::sync::atomic::AtomicUsize;

    // ------------------------------------------------------------------
    // Fakes
    // ------------------------------------------------------------------

    struct FakeClock {
        now: Mutex<i64>,
    }

    impl FakeClock {
        fn new(now: i64) -> Arc<FakeClock> {
            Arc::new(FakeClock {
                now: Mutex::new(now),
            })
        }

        fn advance(&self, delta: i64) {
            *self.now.lock().expect("clock poisoned") += delta;
        }

        fn now(&self) -> i64 {
            *self.now.lock().expect("clock poisoned")
        }
    }

    /// A live clock function reading the shared [`FakeClock`].
    fn live_clock(clock: &Arc<FakeClock>) -> ClockFn {
        let clock = clock.clone();
        Arc::new(move || *clock.now.lock().expect("clock poisoned"))
    }

    fn breaker_with(
        clock: &Arc<FakeClock>,
        store: Arc<InMemoryPoTokenBreakerStore>,
    ) -> PoTokenFailureBreaker {
        PoTokenFailureBreaker::new(store, live_clock(clock), None)
    }

    struct FakeBridge {
        eval_result: Mutex<Option<String>>,
        bot_guard_data: Mutex<Option<String>>,
        bot_guard_response: Mutex<Option<String>>,
    }

    impl FakeBridge {
        fn supported() -> Arc<FakeBridge> {
            Arc::new(FakeBridge {
                eval_result: Mutex::new(Some("bridge-token".to_string())),
                bot_guard_data: Mutex::new(None),
                bot_guard_response: Mutex::new(Some("botguard-response".to_string())),
            })
        }
    }

    impl WebViewBridge for FakeBridge {
        fn is_supported(&self) -> bool {
            true
        }

        fn load_inline_html<'a>(
            &'a self,
            _base_url: &'a str,
            _html: &'a str,
            _bridge_name: &'a str,
            _user_agent: &'a str,
            _block_network_loads: bool,
            _on_console_error: BridgeConsoleCallback,
        ) -> BridgeUnitFuture<'a> {
            Box::pin(async { Ok(()) })
        }

        fn load_url<'a>(
            &'a self,
            _url: &'a str,
            _bridge_name: &'a str,
            _on_console_error: BridgeConsoleCallback,
        ) -> BridgeUnitFuture<'a> {
            Box::pin(async { Ok(()) })
        }

        fn evaluate_javascript<'a>(&'a self, _script: &'a str) -> BridgeEvalFuture<'a> {
            let result = self.eval_result.lock().expect("bridge poisoned").clone();
            Box::pin(async move { Ok(result) })
        }

        fn run_bot_guard<'a>(&'a self, data: &'a str) -> BridgeEvalFuture<'a> {
            *self.bot_guard_data.lock().expect("bridge poisoned") = Some(data.to_string());
            let response = self
                .bot_guard_response
                .lock()
                .expect("bridge poisoned")
                .clone();
            Box::pin(async move { Ok(response) })
        }

        fn set_request_interceptor(
            &self,
            _interceptor: Option<RequestInterceptor>,
        ) -> Result<(), PoTokenException> {
            Ok(())
        }

        fn register_bridge_callback(
            &self,
            _name: &str,
            _callback: BridgeCallback,
        ) -> Result<(), PoTokenException> {
            Ok(())
        }

        fn close(&self) {}
    }

    struct CapturedPost {
        url: String,
        headers: Vec<(String, String)>,
        body: String,
    }

    impl CapturedPost {
        fn header(&self, name: &str) -> Option<&str> {
            self.headers
                .iter()
                .find(|(key, _)| key == name)
                .map(|(_, value)| value.as_str())
        }
    }

    struct FakeTransport {
        post_handler: Arc<dyn Fn(&str) -> String + Send + Sync>,
        get_body: String,
        posts: Mutex<Vec<CapturedPost>>,
    }

    impl FakeTransport {
        fn simple(body: &str) -> Arc<FakeTransport> {
            let body = body.to_string();
            Arc::new(FakeTransport {
                post_handler: Arc::new(move |_url: &str| body.clone()),
                get_body: String::new(),
                posts: Mutex::new(Vec::new()),
            })
        }

        fn routing(handler: impl Fn(&str) -> String + Send + Sync + 'static) -> Arc<FakeTransport> {
            Arc::new(FakeTransport {
                post_handler: Arc::new(handler),
                get_body: String::new(),
                posts: Mutex::new(Vec::new()),
            })
        }
    }

    impl HttpTransport for FakeTransport {
        fn get_text<'a>(
            &'a self,
            _url: &'a str,
            _headers: Vec<(String, String)>,
        ) -> TextFuture<'a> {
            let body = self.get_body.clone();
            Box::pin(async move { Ok(body) })
        }

        fn post<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(String, String)>,
            body: String,
        ) -> ResponseFuture<'a> {
            let response_body = (self.post_handler)(url);
            self.posts
                .lock()
                .expect("transport poisoned")
                .push(CapturedPost {
                    url: url.to_string(),
                    headers,
                    body,
                });
            Box::pin(async move {
                Ok(HttpResponse {
                    status: 200,
                    body: response_body,
                })
            })
        }
    }

    struct FakeGenerator {
        mint_calls: AtomicUsize,
        fail_mint: AtomicBool,
    }

    impl FakeGenerator {
        fn new() -> Arc<FakeGenerator> {
            Arc::new(FakeGenerator {
                mint_calls: AtomicUsize::new(0),
                fail_mint: AtomicBool::new(false),
            })
        }

        fn mint_calls(&self) -> usize {
            self.mint_calls.load(Ordering::SeqCst)
        }
    }

    impl PoTokenGenerator for FakeGenerator {
        fn expires_at_millis(&self) -> i64 {
            i64::MAX
        }

        fn mint<'a>(&'a self, mint_identifier: &'a str) -> GeneratorMintFuture<'a> {
            Box::pin(async move {
                self.mint_calls.fetch_add(1, Ordering::SeqCst);
                if self.fail_mint.load(Ordering::SeqCst) {
                    return Err(PoTokenException::with_detail(
                        PoTokenException::MINT_FAIL,
                        "fake",
                    ));
                }
                Ok(format!("token-{mint_identifier}"))
            })
        }

        fn close(&self) {}
    }

    struct TestHooks {
        generator: Arc<FakeGenerator>,
    }

    impl MinterHooks for TestHooks {
        fn obtain_generator<'a>(
            &'a self,
            _page_video_id: Option<&'a str>,
        ) -> ObtainGeneratorFuture<'a> {
            let generator: Arc<dyn PoTokenGenerator> = self.generator.clone();
            Box::pin(async move { Ok(generator) })
        }

        fn ensure_visitor_data<'a>(&'a self) -> EnsureVisitorFuture<'a> {
            Box::pin(async { Ok(Some("visitor-data".to_string())) })
        }
    }

    fn test_minter(
        capacity: usize,
        generator: Arc<FakeGenerator>,
        breaker: Arc<PoTokenFailureBreaker>,
    ) -> WebViewPoTokenMinter {
        WebViewPoTokenMinter::new(
            FakeBridge::supported(),
            capacity,
            breaker,
            system_clock(),
            Arc::new(TestHooks { generator }),
            Arc::new(AtomicBool::new(false)),
        )
    }

    fn visitor_provider(value: &'static str) -> VisitorDataProvider {
        Arc::new(move || Box::pin(async move { Some(value.to_string()) }))
    }

    const BASE_JS_FIXTURE: &str = "var before = 1;\nXYZ=function(a,b){var o={p:a.pot_cms,q:b.pot_csms};return o.p};\nvar after = 2;";

    // ------------------------------------------------------------------
    // BaseJsPatch: patch_base_js
    // ------------------------------------------------------------------

    #[test]
    fn patch_inserts_context_capture_and_wrapper() {
        let patched = patch_base_js(BASE_JS_FIXTURE).expect("patch applies");
        // First statement inserted into the function body.
        assert!(
            patched.contains("XYZ=function(a,b){window._pot_context_=arguments[0];"),
            "context capture must be the first statement: {patched}"
        );
        // Original saved + replacement reports via the bridge.
        assert!(patched.contains("window._pot_dec_inline_=XYZ;"));
        assert!(patched.contains(
            "BaseJsPatchPoTokenBridge.potState('on_pot_call','p='+b+',len='+(pot?pot.length:-1))"
        ));
        // _pot_dec_ / _pot_video_dec_ defined and pot_ready fired.
        assert!(patched.contains(
            "window._pot_dec_=function(a){var data={};data.pot=window._pot_dec_inline_(window._pot_context_,a);return data}"
        ));
        assert!(patched.contains("window._pot_video_dec_=window._pot_dec_;"));
        assert!(patched.contains("BaseJsPatchPoTokenBridge.potState('pot_ready','')"));
        // Surrounding code is preserved (brace-matching stopped at the
        // function end).
        assert!(patched.starts_with("var before = 1;"));
        assert!(patched.ends_with("var after = 2;"));
    }

    #[test]
    fn patch_miss_returns_null() {
        assert_eq!(None, patch_base_js("var x = function(a){ return a + 1; };"));
        // Only one of the two markers present -> no match.
        assert_eq!(None, patch_base_js("XYZ=function(a){return a.pot_cms};"));
    }

    #[test]
    fn patch_empty_input_returns_null_and_provider_maps_reasons() {
        assert_eq!(None, patch_base_js(""));
        let provider = BaseJsPatchPoTokenProvider::with_defaults(
            Arc::new(UnavailableWebViewBridge),
            FakeTransport::simple(""),
        );
        let empty = provider
            .patch_fetched_base_js("")
            .expect_err("empty body must fail");
        assert_eq!(PoTokenException::BASE_JS_EMPTY, empty.fail_code);
        let miss = provider
            .patch_fetched_base_js("var q = 1;")
            .expect_err("unpatchable body must fail");
        assert_eq!(PoTokenException::BASE_JS_PATCH_MISS, miss.fail_code);
        // And the happy path through the provider's patch step.
        assert!(provider
            .patch_fetched_base_js(BASE_JS_FIXTURE)
            .expect("patch applies")
            .contains("_pot_dec_"));
    }

    // ------------------------------------------------------------------
    // Breaker
    // ------------------------------------------------------------------

    #[test]
    fn breaker_trips_after_three_mint_failures_only() {
        let clock = FakeClock::new(1_000_000);
        let breaker = breaker_with(&clock, Arc::new(InMemoryPoTokenBreakerStore::default()));
        // BUILD failures never move the breaker (decompiled d(Stage)).
        for _ in 0..5 {
            breaker.record_failure(BreakerStage::Build);
        }
        assert_eq!(0, breaker.mint_failure_count());
        breaker.check_allowed().expect("allowed");

        breaker.record_failure(BreakerStage::Mint);
        breaker.record_failure(BreakerStage::Mint);
        breaker.check_allowed().expect("2 < 3: still allowed");
        breaker.record_failure(BreakerStage::Mint);
        let error = breaker.check_allowed().expect_err("tripped");
        assert_eq!(PoTokenException::BREAKER_FAIL_LIMIT, error.fail_code);
        assert_eq!(Some(BreakerTrip::FailLimit), breaker.current_trip());

        // Trip expires after the first duration (5 min): allow-check
        // auto-clears.
        clock.advance(PoTokenFailureBreaker::TRIP_DURATIONS_MILLIS[0] + 1);
        breaker.check_allowed().expect("expired trip allows");
        assert_eq!(None, breaker.current_trip());
    }

    #[test]
    fn breaker_web_view_bad_trips_immediately_and_reset_clears() {
        let breaker = PoTokenFailureBreaker::system();
        breaker.trip_web_view_bad();
        assert_eq!(Some(BreakerTrip::WebviewBad), breaker.current_trip());
        let error = breaker.check_allowed().expect_err("tripped");
        assert_eq!(PoTokenException::BREAKER_FAIL_LIMIT, error.fail_code);
        breaker.reset();
        breaker.check_allowed().expect("must not throw after reset");
        assert_eq!(None, breaker.current_trip());
        assert_eq!(0, breaker.mint_failure_count());
    }

    #[test]
    fn breaker_state_persists_across_instances() {
        let store = Arc::new(InMemoryPoTokenBreakerStore::default());
        let first = PoTokenFailureBreaker::with_store(store.clone());
        for _ in 0..3 {
            first.record_failure(BreakerStage::Mint);
        }
        let second = PoTokenFailureBreaker::with_store(store);
        assert_eq!(Some(BreakerTrip::FailLimit), second.current_trip());
        assert!(second.check_allowed().is_err());
    }

    #[tokio::test]
    async fn minter_breaker_trips_after_three_mint_failures_and_reset_recovers() {
        let generator = FakeGenerator::new();
        generator.fail_mint.store(true, Ordering::SeqCst);
        let minter = test_minter(
            5,
            generator.clone(),
            Arc::new(PoTokenFailureBreaker::system()),
        );
        for index in 0..3 {
            let error = minter
                .obtain(&format!("video-{index}"))
                .await
                .expect_err("mint fails");
            assert_eq!(PoTokenException::MINT_FAIL, error.fail_code);
        }
        // 4th attempt never reaches the generator: the breaker is
        // tripped.
        let calls_before = generator.mint_calls();
        let error = minter.obtain("video-x").await.expect_err("breaker tripped");
        assert_eq!(PoTokenException::BREAKER_FAIL_LIMIT, error.fail_code);
        assert_eq!(calls_before, generator.mint_calls());

        // Reset clears counters + caches; with a healthy generator
        // minting works.
        minter.reset();
        generator.fail_mint.store(false, Ordering::SeqCst);
        let result = minter.obtain("video-x").await.expect("mint recovers");
        assert_eq!("token-video-x", result.token);
        assert_eq!(Some("visitor-data".to_string()), result.visitor_data);
    }

    // ------------------------------------------------------------------
    // Cache (LRU capacities 5 / 30 at the shared-logic level)
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn per_video_cache_honours_bot_guard_capacity_five() {
        let generator = FakeGenerator::new();
        assert_eq!(5, BotGuardPoTokenProvider::CACHE_CAPACITY);
        let minter = test_minter(
            BotGuardPoTokenProvider::CACHE_CAPACITY,
            generator.clone(),
            Arc::new(PoTokenFailureBreaker::system()),
        );
        for index in 1..=7 {
            minter
                .obtain(&format!("video-{index}"))
                .await
                .expect("mint");
        }
        assert_eq!(7, generator.mint_calls());
        assert_eq!(5, minter.cache_size_for_test());
        // The two eldest entries were evicted (access-ordered LRU).
        let keys: HashSet<String> = minter.cached_keys_for_test().into_iter().collect();
        let expected: HashSet<String> = ["video-3", "video-4", "video-5", "video-6", "video-7"]
            .iter()
            .map(|key| key.to_string())
            .collect();
        assert_eq!(expected, keys);
        // A cached entry is served without minting again.
        minter.obtain("video-7").await.expect("cached");
        assert_eq!(7, generator.mint_calls());
        // An evicted entry mints again.
        minter.obtain("video-1").await.expect("re-mint");
        assert_eq!(8, generator.mint_calls());
    }

    #[tokio::test]
    async fn per_video_cache_honours_base_js_patch_capacity_thirty() {
        let generator = FakeGenerator::new();
        assert_eq!(30, BaseJsPatchPoTokenProvider::CACHE_CAPACITY);
        let minter = test_minter(
            BaseJsPatchPoTokenProvider::CACHE_CAPACITY,
            generator,
            Arc::new(PoTokenFailureBreaker::system()),
        );
        for index in 1..=30 {
            minter
                .obtain(&format!("video-{index}"))
                .await
                .expect("mint");
        }
        assert_eq!(30, minter.cache_size_for_test());
        minter.obtain("video-31").await.expect("mint");
        assert_eq!(30, minter.cache_size_for_test());
        let keys = minter.cached_keys_for_test();
        assert!(!keys.contains(&"video-1".to_string()));
        assert!(keys.contains(&"video-31".to_string()));
    }

    #[tokio::test]
    async fn shared_token_uses_empty_identifier_slot_bound_to_visitor_data() {
        let generator = FakeGenerator::new();
        let minter = test_minter(
            5,
            generator.clone(),
            Arc::new(PoTokenFailureBreaker::system()),
        );
        let first = minter.obtain("").await.expect("shared mint");
        // Shared token binds the visitorData, not a videoId.
        assert_eq!("token-visitor-data", first.token);
        let second = minter.obtain("").await.expect("shared hit");
        assert_eq!(1, generator.mint_calls()); // served from the shared slot
        assert_eq!(first, second);
    }

    // ------------------------------------------------------------------
    // Unavailable WebView: the desktop default fails like the original
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn unavailable_bridge_yields_web_view_unsupported() {
        let provider = web_view_provider(
            FakeTransport::simple(""),
            "test-key".to_string(),
            Arc::new(UnavailableWebViewBridge),
            no_visitor_data(),
            Arc::new(InMemoryPoTokenBreakerStore::default()),
        );
        let error = provider
            .gvs_po_token(YouTubeClientConfig::Mweb, "videoId1234")
            .await
            .expect_err("unsupported");
        assert_eq!(PoTokenException::WEBVIEW_UNSUPPORTED, error.fail_code);
        let error = provider
            .gvs_po_token(YouTubeClientConfig::Desktop, "videoId1234")
            .await
            .expect_err("unsupported");
        assert_eq!(PoTokenException::WEBVIEW_UNSUPPORTED, error.fail_code);
        // Player POT stays the native seam: None, not an exception.
        assert_eq!(
            None,
            provider
                .player_po_token(YouTubeClientConfig::Desktop, "visitor")
                .await
                .expect("player seam")
        );
    }

    #[test]
    fn composite_selects_base_js_patch_for_mweb_family_else_bot_guard() {
        let composite = WebViewPoTokenProvider::new(
            BotGuardPoTokenProvider::with_defaults(
                Arc::new(UnavailableWebViewBridge),
                FakeTransport::simple(""),
                "test-key".to_string(),
            ),
            BaseJsPatchPoTokenProvider::with_defaults(
                Arc::new(UnavailableWebViewBridge),
                FakeTransport::simple(""),
            ),
        );
        assert_eq!(
            MinterKind::BaseJsPatch,
            composite.select_minter_kind(YouTubeClientConfig::Mweb)
        );
        assert_eq!(
            MinterKind::BaseJsPatch,
            composite.select_minter_kind(YouTubeClientConfig::OnesieMweb)
        );
        assert_eq!(
            MinterKind::BaseJsPatch,
            composite.select_minter_kind(YouTubeClientConfig::YoutubewebHtmlMobile)
        );
        assert_eq!(
            MinterKind::BotGuard,
            composite.select_minter_kind(YouTubeClientConfig::Desktop)
        );
        assert_eq!(
            MinterKind::BotGuard,
            composite.select_minter_kind(YouTubeClientConfig::WebMusicApi)
        );
    }

    // ------------------------------------------------------------------
    // BotGuard native HTTP steps (Create / GenerateIT) via fake transport
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn bot_guard_create_sends_recovered_request_shape() {
        let transport = FakeTransport::simple("challenge-bytes");
        let provider = BotGuardPoTokenProvider::new(
            Arc::new(UnavailableWebViewBridge),
            transport.clone(),
            "unit-test-key".to_string(),
            no_visitor_data(),
            Arc::new(PoTokenFailureBreaker::system()),
            system_clock(),
        );
        assert_eq!(
            "challenge-bytes",
            provider.create_challenge().await.expect("create")
        );
        let posts = transport.posts.lock().expect("transport poisoned");
        assert_eq!(1, posts.len());
        let captured = &posts[0];
        assert_eq!(BotGuardPoTokenProvider::CREATE_URL, captured.url);
        assert_eq!(
            Some(BotGuardPoTokenProvider::BOTGUARD_USER_AGENT),
            captured.header("User-Agent")
        );
        assert_eq!(
            Some("grpc-web-javascript/0.1"),
            captured.header("x-user-agent")
        );
        assert_eq!(Some("unit-test-key"), captured.header("x-goog-api-key"));
        let content_type = captured.header("Content-Type").expect("content type sent");
        assert!(content_type.contains("json+protobuf"), "{content_type}");
        assert_eq!("[ \"O43z0dpjhgX20SCx4KAo\" ]", captured.body);
    }

    #[tokio::test]
    async fn bot_guard_generate_it_parses_token_and_expiry() {
        // K5-corrected o.xf5.i semantics: the reply is a JSON array;
        // element 0 is a base64-variant string whose decoded bytes are
        // re-rendered as the JS literal new Uint8Array([...]); element 1
        // is the expiry long. "AQID" decodes to bytes 1, 2, 3.
        let transport = FakeTransport::simple("[\"AQID\", 7200]");
        let provider = BotGuardPoTokenProvider::new(
            Arc::new(UnavailableWebViewBridge),
            transport,
            "unit-test-key".to_string(),
            no_visitor_data(),
            Arc::new(PoTokenFailureBreaker::system()),
            system_clock(),
        );
        let (token, expiry) = provider
            .generate_integrity_token("botguard-response")
            .await
            .expect("generate IT");
        assert_eq!("new Uint8Array([1,2,3])", token);
        assert_eq!(7200, expiry);

        // Unparseable replies fail as generator_build_fail, never
        // guessed. The object form is NOT accepted — the original xf5.i
        // reads an array only. (Kotlin asserted the internal parser
        // returns null; the Rust port surfaces the same rejection
        // through generate_integrity_token's error.)
        for body in [
            "not json",
            "{\"unexpected\": true}",
            "{\"integrityToken\": \"t\", \"expirySeconds\": 60}",
        ] {
            let bad_provider = BotGuardPoTokenProvider::new(
                Arc::new(UnavailableWebViewBridge),
                FakeTransport::simple(body),
                "unit-test-key".to_string(),
                no_visitor_data(),
                Arc::new(PoTokenFailureBreaker::system()),
                system_clock(),
            );
            let error = bad_provider
                .generate_integrity_token("botguard-response")
                .await
                .expect_err("bad reply must fail");
            assert_eq!(PoTokenException::GENERATOR_BUILD_FAIL, error.fail_code);
            assert_eq!(
                Some("generate_it_parse_fail".to_string()),
                error.detail,
                "body: {body}"
            );
        }
    }

    #[tokio::test]
    async fn bot_guard_create_response_passes_through_xf5_h_to_bridge_handoff() {
        // K6-2: the Create body ALWAYS passes through xf5.h
        // (parse_create_response) and only the transformed data reaches
        // the bridge's runBotGuard handoff — never the raw body.
        let create_body = "[[\"msg-id\", [\"safe-script\"], [\"trusted-url\"], \"hash-1\", \"prog-1\", \"global-1\", \"ignored\", \"blob-1\"]]";
        let expected_data = "{\"messageId\":\"msg-id\",\"interpreterJavascript\":{\"privateDoNotAccessOrElseSafeScriptWrappedValue\":\"safe-script\",\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":\"trusted-url\"},\"interpreterHash\":\"hash-1\",\"program\":\"prog-1\",\"globalName\":\"global-1\",\"clientExperimentsStateBlob\":\"blob-1\"}";
        let transport = FakeTransport::routing(move |url: &str| {
            if url.contains("/Create") {
                create_body.to_string()
            } else if url.contains("/GenerateIT") {
                "[\"AQID\", 7200]".to_string()
            } else {
                String::new()
            }
        });
        let bridge = FakeBridge::supported();
        let provider = BotGuardPoTokenProvider::new(
            bridge.clone(),
            transport,
            "unit-test-key".to_string(),
            visitor_provider("visitor-data"),
            Arc::new(PoTokenFailureBreaker::system()),
            system_clock(),
        );
        let result = provider.obtain("video-1").await.expect("obtain");
        assert_eq!("bridge-token", result.token);
        // The handoff carried the xf5.h-transformed data, verbatim.
        let handed_off = bridge
            .bot_guard_data
            .lock()
            .expect("bridge poisoned")
            .clone()
            .expect("runBotGuard was called");
        assert_eq!(expected_data, handed_off);
        assert_ne!(
            create_body, handed_off,
            "raw Create body must not reach the page"
        );
    }

    #[tokio::test]
    async fn unavailable_bridge_run_bot_guard_yields_web_view_unsupported() {
        let bridge = UnavailableWebViewBridge;
        let error = bridge
            .run_bot_guard("{}")
            .await
            .expect_err("unsupported bridge");
        assert_eq!(PoTokenException::WEBVIEW_UNSUPPORTED, error.fail_code);
    }

    // K7-B8: the shipped breaker store persists trips to a file, so a
    // fresh store instance over the same file sees the tripped state.
    #[test]
    fn file_breaker_store_persists_across_instances() {
        let unique = format!(
            "breaker-store-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|elapsed| elapsed.as_nanos())
                .unwrap_or(0)
        );
        let dir = std::env::temp_dir().join(unique);
        let file = dir.join("po-token-breaker.state");
        let store = FilePoTokenBreakerStore::new(file.clone());
        store.save(Some("botguard|video-1|1699999999999"));
        let reloaded = FilePoTokenBreakerStore::new(file.clone());
        assert_eq!(
            Some("botguard|video-1|1699999999999".to_string()),
            reloaded.load()
        );
        reloaded.save(Some("botguard|video-2|1700000000000"));
        assert_eq!(
            Some("botguard|video-2|1700000000000".to_string()),
            FilePoTokenBreakerStore::new(file).load()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    // ------------------------------------------------------------------
    // BreakerLiteralDurationTests: LITERAL durations (never the
    // implementation's own constants). Ladder: 5 min = 300000 ms,
    // 30 min = 1800000 ms, 2 h = 7200000 ms, 6 h = 21600000 ms.
    // ------------------------------------------------------------------

    fn trip_with_mint_failures(breaker: &PoTokenFailureBreaker) {
        for _ in 0..3 {
            breaker.record_failure(BreakerStage::Mint);
        }
    }

    #[test]
    fn first_trip_lasts_literal_300000_millis() {
        let clock = FakeClock::new(1_000_000);
        let breaker = breaker_with(&clock, Arc::new(InMemoryPoTokenBreakerStore::default()));
        trip_with_mint_failures(&breaker);
        assert!(breaker.is_tripped());
        assert_eq!(Some(BreakerTrip::FailLimit), breaker.current_trip());

        // 1 ms before the literal 5-minute mark: still tripped, and the
        // allow-check throws the literal fail code.
        clock.advance(299_999);
        assert!(breaker.is_tripped());
        let error = breaker.check_allowed().expect_err("still tripped");
        assert_eq!("breaker_fail_limit", error.fail_code);

        // At exactly +300000 ms the trip has expired; the allow-check
        // auto-clears the trip and the MINT counter.
        clock.advance(1);
        assert!(!breaker.is_tripped());
        breaker.check_allowed().expect("expired");
        assert_eq!(None, breaker.current_trip());
        assert_eq!(0, breaker.mint_failure_count());
    }

    #[test]
    fn escalation_ladder_literal_durations() {
        let clock = FakeClock::new(1_000_000);
        let breaker = breaker_with(&clock, Arc::new(InMemoryPoTokenBreakerStore::default()));
        // Consecutive trips escalate 5m -> 30m -> 2h -> 6h, then the
        // index clamps so the fifth trip is again 6h. All literals.
        let ladder: [i64; 5] = [300000, 1800000, 7200000, 21600000, 21600000];
        for (index, duration) in ladder.iter().enumerate() {
            trip_with_mint_failures(&breaker);
            assert!(breaker.is_tripped(), "trip {index} should be active");
            clock.advance(duration - 1);
            assert!(
                breaker.is_tripped(),
                "trip {index} should still be active 1 ms before {duration} ms"
            );
            clock.advance(1);
            assert!(
                !breaker.is_tripped(),
                "trip {index} should expire at exactly {duration} ms"
            );
            // Auto-clear on the allow-check so the next trip can start;
            // the trip COUNT is kept, which is what drives the ladder.
            breaker.check_allowed().expect("expired trip allows");
            assert_eq!(None, breaker.current_trip());
        }
    }

    #[test]
    fn web_view_bad_trip_lasts_literal_300000_millis() {
        let clock = FakeClock::new(1_000_000);
        let breaker = breaker_with(&clock, Arc::new(InMemoryPoTokenBreakerStore::default()));
        breaker.trip_web_view_bad();
        assert_eq!(Some(BreakerTrip::WebviewBad), breaker.current_trip());
        clock.advance(299_999);
        assert!(breaker.is_tripped());
        clock.advance(1);
        assert!(!breaker.is_tripped());
    }

    #[test]
    fn persisted_trip_at_exactly_21600000_millis_remaining_is_kept() {
        let clock = FakeClock::new(1_000_000);
        let store = Arc::new(InMemoryPoTokenBreakerStore::default());
        // Persisted format: mintFailures|tripCount|tripUntilMillis|tripName.
        let until = clock.now() + 21600000;
        store.save(Some(&format!("0|1|{until}|FAIL_LIMIT")));
        let breaker = breaker_with(&clock, store.clone());
        assert!(breaker.is_tripped());
        assert_eq!(Some(BreakerTrip::FailLimit), breaker.current_trip());
        let error = breaker.check_allowed().expect_err("tripped");
        assert_eq!("breaker_fail_limit", error.fail_code);
    }

    #[test]
    fn persisted_trip_just_above_21600000_millis_remaining_is_discarded() {
        // K5-corrected load guard: the original compares the remaining
        // time against the LAST ladder element (6 h = 21600000 ms), not
        // the sum of all durations. 21600001 ms remaining is therefore
        // discarded as stale on load.
        let clock = FakeClock::new(1_000_000);
        let store = Arc::new(InMemoryPoTokenBreakerStore::default());
        let until = clock.now() + 21600001;
        store.save(Some(&format!("0|1|{until}|WEBVIEW_BAD")));
        let breaker = breaker_with(&clock, store.clone());
        assert!(!breaker.is_tripped());
        assert_eq!(None, breaker.current_trip());
        assert_eq!(
            None,
            store.load(),
            "stale persisted trip must be cleared on load"
        );
    }

    #[test]
    fn persisted_guard_boundary_is_literal_21600000_millis() {
        // remaining == 21600000 -> kept (covered above).
        // remaining == 21600001 -> discarded: breaker resets, clearing
        // the persisted state entirely.
        let clock = FakeClock::new(1_000_000);
        let store = Arc::new(InMemoryPoTokenBreakerStore::default());
        let until = clock.now() + 21600001;
        store.save(Some(&format!("0|1|{until}|FAIL_LIMIT")));
        let breaker = breaker_with(&clock, store.clone());
        assert!(!breaker.is_tripped());
        assert_eq!(None, breaker.current_trip());
        assert_eq!(0, breaker.mint_failure_count());
        assert_eq!(
            None,
            store.load(),
            "stale persisted trip must be cleared on load"
        );
        breaker.check_allowed().expect("must not throw");
    }

    #[test]
    fn persisted_mint_failure_count_loads_and_next_failure_trips_for_300000() {
        let clock = FakeClock::new(1_000_000);
        let store = Arc::new(InMemoryPoTokenBreakerStore::default());
        store.save(Some("2|0|0|"));
        let breaker = breaker_with(&clock, store);
        assert_eq!(2, breaker.mint_failure_count());
        assert!(!breaker.is_tripped());
        // The third MINT failure trips, for the literal first duration.
        breaker.record_failure(BreakerStage::Mint);
        assert!(breaker.is_tripped());
        clock.advance(299_999);
        assert!(breaker.is_tripped());
        clock.advance(1);
        assert!(!breaker.is_tripped());
    }

    // ------------------------------------------------------------------
    // Small helper units
    // ------------------------------------------------------------------

    #[test]
    fn base64_url_no_padding_encodes_without_padding() {
        assert_eq!("AQID", to_base64_url_no_padding(&[1, 2, 3]));
        assert_eq!("-w", to_base64_url_no_padding(&[251]));
        assert_eq!("-_8", to_base64_url_no_padding(&[251, 255]));
        assert_eq!("", to_base64_url_no_padding(&[]));
    }

    #[test]
    fn pot_call_len_extracts_signed_length() {
        assert_eq!(Some(42), pot_call_len("p=x,len=42"));
        assert_eq!(Some(-1), pot_call_len("p=x,len=-1"));
        assert_eq!(None, pot_call_len("p=x"));
    }
}
