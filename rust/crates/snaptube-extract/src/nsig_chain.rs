//! The nsig supplier chain, ported from the Kotlin `NsigChain.kt`
//! (RE doc 04 §2; the `o.eg1` "combine" composite, restructured in
//! Wave K8.2 into distinguishable supplier legs):
//!
//!  1. [`ZncWebViewLeg`] — `znc`, type "webview": FIRST on a modern
//!     player. Tries `l9d.b` (failure → no result); on no result, the
//!     URL-helper fallback (`b.j` → the `g.*` helper class). Builds its
//!     script via `oe8` and executes through the
//!     [`WebViewDecipherBridge`] seam. The resolved name is cached; a
//!     `ymc.l`-classified failure clears the cache.
//!  2. [`TemplateNsigLeg`] "new_pipe" — `vd7`: name resolution is
//!     `l9d.b` verbatim ([`PatternNFunctionNameResolver`], already in
//!     `signature.rs`); execution is the `deobfuscation/a` template.
//!  3. [`TemplateNsigLeg`] "dlp" — `iz1`: its own resolver
//!     ([`DlpNFunctionNameResolver`]), same template. The composite
//!     adds it only on SDK >= 23 and its pattern stage is SDK >= 26
//!     gated — desktop takes the modern branches unconditionally.
//!  4. [`DescrambleNsigLeg`] — `t2d`, type "youtube_js": no template;
//!     its own descramble pattern ([`DescrambleNSig`]) + `zf5.b`.
//!
//! [`Eg1NsigChain`] is `eg1.a` verbatim: suppliers are tried in order,
//! the first non-empty result wins; failures are caught per supplier,
//! the FIRST failure is remembered and rethrown if all fail (wrapped
//! as `"deobfuscated fail"` when it is not already a player-JS
//! failure); if every supplier returned empty without throwing, the
//! failure is `"can not deobfuscate param"`.
//!
//! Dependency on the sibling `decipher_stages` module (Wave R4, ported
//! in parallel from Kotlin `DecipherStages.kt`): this file uses
//! `crate::decipher_stages::{Zf5Stage, Oe8Scripts,
//! L9dSourceExtraction, UrlHelperClassExtractor}` with the
//! Kotlin-shaped API — `Zf5Stage::execute(&self, script, name, value)
//! -> Result<Option<String>, _>`, `Oe8Scripts::plain / url_helper`
//! (infallible `String` builders), `L9dSourceExtraction::extract(js,
//! name, &zf5) -> Result<String, _>` and
//! `UrlHelperClassExtractor::extract(js, Option<&JsFuncSignature>)
//! -> Result<Option<String>, _>`. Stage errors are consumed through
//! their `Display` message only, so the exact stage error types are
//! the coordinator's reconciliation point (see the wave report).
//!
//! Transcription notes (patterns re-diffed against `NsigChain.kt`):
//!  - The Rust `regex` crate supports neither backreferences nor
//!    lookahead. `ne8`'s PATTERN_A uses both (`\k<q1>`, `(?!…)`), so
//!    it is ported as a hand-written scanner implementing exactly the
//!    pattern's grammar (see [`Ne8Preamble`]).
//!  - The `iz1` PATTERN_D / PATTERN_E backreferences (`(\1)`, `(\3)`)
//!    are transcribed as looser patterns whose extra capture groups
//!    are then required to be EQUAL to the group the backreference
//!    pinned — the R3 house approach from `signature.rs`; the first
//!    equality-satisfying match wins.
//!  - PATTERN_F's tempered lazy body (`(?:(?!\};).)+?`) is ported as
//!    a head-pattern scan plus an explicit "body contains no `};`"
//!    check, which is exactly the tempered condition.
//!  - The `ne8.d` guard strip's `(["'])undefined\1` alternative is
//!    written as the two literal quoted forms (`"undefined"` /
//!    `'undefined'`), which is the same language.
//!  - Kotlin exceptions carry causes; [`PlayerJsException`] (in
//!    `signature.rs`) deliberately does not. The chain's semantics
//!    depend on both the player-JS-vs-generic distinction and the
//!    cause chain (`ymc.l` walks causes), so the legs surface
//!    failures as [`NsigError`], which carries both.

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};

use regex::Regex;
use serde_json::Value;

use crate::decipher_stages::{L9dSourceExtraction, Oe8Scripts, UrlHelperClassExtractor, Zf5Stage};
use crate::signature::{
    JsFuncSignature, NFunctionExtractor, NFunctionNameResolver, PatternNFunctionNameResolver,
    PlayerJsException,
};

// ---------------------------------------------------------------------------
// Chain failure type (Kotlin: the legs' thrown Exceptions, with causes)
// ---------------------------------------------------------------------------

/// Whether a chain failure is the source's `ParsingException`
/// analogue ([`PlayerJsException`]) or any other exception. The
/// distinction is load-bearing: `eg1` rethrows player-JS failures
/// unwrapped, and the template legs cache player-JS build failures
/// as-is but wrap generic ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NsigErrorKind {
    PlayerJs,
    Other,
}

/// One nsig-chain failure: a message, a player-JS-vs-generic kind, and
/// the optional cause chain (Kotlin `Throwable.cause`), which
/// [`YmcFailureClassification`] walks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NsigError {
    pub kind: NsigErrorKind,
    pub message: String,
    pub cause: Option<Box<NsigError>>,
}

impl NsigError {
    pub fn player(message: impl Into<String>) -> Self {
        NsigError {
            kind: NsigErrorKind::PlayerJs,
            message: message.into(),
            cause: None,
        }
    }

    pub fn player_with_cause(message: impl Into<String>, cause: NsigError) -> Self {
        NsigError {
            kind: NsigErrorKind::PlayerJs,
            message: message.into(),
            cause: Some(Box::new(cause)),
        }
    }

    pub fn other(message: impl Into<String>) -> Self {
        NsigError {
            kind: NsigErrorKind::Other,
            message: message.into(),
            cause: None,
        }
    }

    pub fn other_with_cause(message: impl Into<String>, cause: NsigError) -> Self {
        NsigError {
            kind: NsigErrorKind::Other,
            message: message.into(),
            cause: Some(Box::new(cause)),
        }
    }

    pub fn is_player_js(&self) -> bool {
        self.kind == NsigErrorKind::PlayerJs
    }

    /// The [`PlayerJsException`] view of this failure (message only —
    /// the crate's established convention drops the cause there).
    pub fn to_player_js(&self) -> PlayerJsException {
        PlayerJsException::new(self.message.clone())
    }
}

impl From<PlayerJsException> for NsigError {
    fn from(e: PlayerJsException) -> Self {
        NsigError::player(e.message)
    }
}

impl From<WebViewDecipherException> for NsigError {
    fn from(e: WebViewDecipherException) -> Self {
        match e.cause {
            Some(cause) => NsigError::other_with_cause(e.message, NsigError::from(*cause)),
            None => NsigError::other(e.message),
        }
    }
}

impl std::fmt::Display for NsigError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for NsigError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|c| c as &(dyn std::error::Error + 'static))
    }
}

// ---------------------------------------------------------------------------
// o.bi2 / o.ci2 — the supplier interface + its input value class
// ---------------------------------------------------------------------------

/// Mirror of `o.ci2` (`DeobfuscationInput(playerCode=<base.js>,
/// knownSignature=<JsFuncSignature>)`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeobfuscationInput {
    pub player_code: String,
    pub known_signature: Option<JsFuncSignature>,
}

/// The boxed future returned by [`NsigSupplierLeg::deobfuscate`].
pub type NsigFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, NsigError>> + Send + 'a>>;

/// Mirror of `o.bi2`: one nsig supplier leg.
pub trait NsigSupplierLeg: Send + Sync {
    /// The recovered type name (`bi2.getType()`; `leg_type` because
    /// `type` is a Rust keyword).
    fn leg_type(&self) -> &str;

    /// `bi2.a(input, obfuscatedParam)`: the deobfuscated value, or
    /// `None`/empty for "no result" (the composite then tries the
    /// next leg). Failures are returned as `Err`, as the source
    /// throws.
    fn deobfuscate<'a>(&'a self, input: &'a DeobfuscationInput, n_value: &'a str)
        -> NsigFuture<'a>;
}

// ---------------------------------------------------------------------------
// o.eg1 — the composite dispatcher (type "combine")
// ---------------------------------------------------------------------------

/// Port of `o.eg1`: the ordered composite. The constructor's SDK >= 23
/// gate for the dlp leg is taken unconditionally on desktop (there is
/// no SDK; the modern branch is the only honest one, as in K7).
pub struct Eg1NsigChain {
    legs: Vec<Arc<dyn NsigSupplierLeg>>,
    last_winning_leg: Mutex<Option<usize>>,
    /// Typed handles to the standalone legs, present only for chains
    /// built by [`Eg1NsigChain::standard`] — the manager's winner
    /// caching (Kotlin `runNsigChain`) needs the winning template /
    /// descramble leg's script + name, which the trait objects alone
    /// cannot give back. Order: (vd7 "new_pipe", iz1 "dlp",
    /// t2d "youtube_js").
    standard_legs: Option<(
        Arc<TemplateNsigLeg>,
        Arc<TemplateNsigLeg>,
        Arc<DescrambleNsigLeg>,
    )>,
}

impl Eg1NsigChain {
    pub fn new(legs: Vec<Arc<dyn NsigSupplierLeg>>) -> Self {
        Eg1NsigChain {
            legs,
            last_winning_leg: Mutex::new(None),
            standard_legs: None,
        }
    }

    /// The chain in the recovered order, as `PlayerJsManager`'s
    /// `runNsigChain` builds it per player: znc "webview" (through
    /// `bridge`, with the injected legacy resolver), vd7 "new_pipe"
    /// (the injected resolver, bound to the located sig function's
    /// name), iz1 "dlp" (its own resolver), t2d "youtube_js".
    pub fn standard(
        bridge: Arc<dyn WebViewDecipherBridge>,
        n_function_name_resolver: Arc<dyn NFunctionNameResolver>,
        zf5: Arc<Zf5Stage>,
        sig_func_name: impl Into<String>,
    ) -> Self {
        let vd7 = Arc::new(TemplateNsigLeg::vd7(
            zf5.clone(),
            n_function_name_resolver.clone(),
            sig_func_name,
        ));
        let dlp = Arc::new(TemplateNsigLeg::dlp(zf5.clone()));
        let t2d = Arc::new(DescrambleNsigLeg::new(zf5));
        let mut chain = Self::new(vec![
            Arc::new(ZncWebViewLeg::new(bridge, n_function_name_resolver)),
            vd7.clone(),
            dlp.clone(),
            t2d.clone(),
        ]);
        chain.standard_legs = Some((vd7, dlp, t2d));
        chain
    }

    /// The winning standalone leg's `(script, name)` for the
    /// manager's fast-path caching, mirroring `runNsigChain`'s
    /// winner block: a template winner contributes its assembled
    /// script + resolved name; a descramble winner contributes its
    /// script + [`DescrambleNSig::FUNCTION_NAME`]; a znc win (or a
    /// chain not built by `standard`) contributes nothing — `None`.
    pub fn winning_script_and_name(&self) -> Option<(Option<String>, Option<String>)> {
        let (vd7, dlp, t2d) = self.standard_legs.as_ref()?;
        match self.last_winning_leg_index()? {
            1 => Some((vd7.assembled_script(), vd7.resolved_name())),
            2 => Some((dlp.assembled_script(), dlp.resolved_name())),
            3 => Some((
                t2d.assembled_script(),
                Some(DescrambleNSig::FUNCTION_NAME.to_string()),
            )),
            _ => None,
        }
    }

    /// The leg that produced the most recent successful result, if
    /// any (Kotlin: the `lastWinningLeg` reference; here its index
    /// into the leg list).
    pub fn last_winning_leg_index(&self) -> Option<usize> {
        *self.last_winning_leg.lock().expect("winning leg poisoned")
    }

    /// The type name of the most recent winning leg, if any.
    pub fn last_winning_leg_type(&self) -> Option<String> {
        self.last_winning_leg_index()
            .map(|i| self.legs[i].leg_type().to_string())
    }

    /// `eg1.a`: try the legs in order; the first non-empty result
    /// wins. (The inherent method returns the non-optional `String`
    /// the Kotlin composite returns; the trait impl wraps it in
    /// `Some`.)
    pub async fn run(
        &self,
        input: &DeobfuscationInput,
        n_value: &str,
    ) -> Result<String, NsigError> {
        let mut first_failure: Option<NsigError> = None;
        for (index, leg) in self.legs.iter().enumerate() {
            match leg.deobfuscate(input, n_value).await {
                Ok(result) => {
                    if let Some(result) = result.filter(|r| !r.is_empty()) {
                        *self.last_winning_leg.lock().expect("winning leg poisoned") = Some(index);
                        return Ok(result);
                    }
                }
                Err(e) => {
                    if first_failure.is_none() {
                        first_failure = Some(if e.is_player_js() {
                            e
                        } else {
                            NsigError::player_with_cause("deobfuscated fail", e)
                        });
                    }
                }
            }
        }
        if let Some(failure) = first_failure {
            return Err(failure);
        }
        Err(NsigError::player("can not deobfuscate param"))
    }
}

impl NsigSupplierLeg for Eg1NsigChain {
    fn leg_type(&self) -> &str {
        "combine"
    }

    fn deobfuscate<'a>(
        &'a self,
        input: &'a DeobfuscationInput,
        n_value: &'a str,
    ) -> NsigFuture<'a> {
        Box::pin(async move { self.run(input, n_value).await.map(Some) })
    }
}

// ---------------------------------------------------------------------------
// o.ymc.l — the WebView failure classification znc's cache reset uses
// ---------------------------------------------------------------------------

/// Port of `o.ymc.l(Throwable)`, recovered verbatim: walk the cause
/// chain (at most 16 links) and report true iff any link's message
/// matches the pattern `Function \S+ is not defined` (a `find()`, not
/// a full match).
pub struct YmcFailureClassification;

impl YmcFailureClassification {
    fn pattern() -> &'static Regex {
        static PATTERN: OnceLock<Regex> = OnceLock::new();
        PATTERN
            .get_or_init(|| Regex::new(r"Function \S+ is not defined").expect("static ymc regex"))
    }

    pub fn is_cache_clearing_failure(error: Option<&NsigError>) -> bool {
        let mut current = error;
        let mut i = 0;
        while let Some(e) = current {
            if i >= 16 {
                break;
            }
            if Self::pattern().is_match(&e.message) {
                return true;
            }
            current = e.cause.as_deref();
            i += 1;
        }
        false
    }
}

// ---------------------------------------------------------------------------
// WebView decipher host seam (Kotlin platform-seams
// WebViewDecipherBridge.kt — the `o.ymc` leg's host capability)
// ---------------------------------------------------------------------------

/// Failure type for the WebView decipher seam. Mirrors the original's
/// `ExtractException(22, …)` failures from `o.ymc.b` ("WebView init
/// timeout", "WebView init fail", "JavaScript execute timeout",
/// "JavaScript execute error: …") at the seam boundary; the nsig
/// chain treats it as an ordinary per-supplier failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewDecipherException {
    pub message: String,
    pub cause: Option<Box<WebViewDecipherException>>,
}

impl WebViewDecipherException {
    pub fn new(message: impl Into<String>) -> Self {
        WebViewDecipherException {
            message: message.into(),
            cause: None,
        }
    }

    pub fn with_cause(message: impl Into<String>, cause: WebViewDecipherException) -> Self {
        WebViewDecipherException {
            message: message.into(),
            cause: Some(Box::new(cause)),
        }
    }
}

impl std::fmt::Display for WebViewDecipherException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for WebViewDecipherException {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        self.cause
            .as_deref()
            .map(|c| c as &(dyn std::error::Error + 'static))
    }
}

/// The boxed future returned by
/// [`WebViewDecipherBridge::execute_decipher`].
pub type WebViewDecipherFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Option<String>, WebViewDecipherException>> + Send + 'a>>;

/// The minimal host capability the nsig chain's WebView leg (`o.znc`)
/// needs: execute ONE whole player script in a WebView and invoke a
/// named top-level function with one string argument — the recovered
/// `ymc.i().b(script, fnName, nValue)` call (doc 04 §2.3).
pub trait WebViewDecipherBridge: Send + Sync {
    /// True when this host can actually run a WebView decipher.
    fn is_supported(&self) -> bool;

    /// Run `script` in the WebView and call `function_name` with
    /// `input` as its single string argument (`ymc.b`). Returns the
    /// function's result stringified, or `None`/empty when the page
    /// produced none.
    fn execute_decipher<'a>(
        &'a self,
        script: &'a str,
        function_name: &'a str,
        input: &'a str,
    ) -> WebViewDecipherFuture<'a>;
}

/// The honest WebView-less host: every call fails exactly as `ymc.b`
/// does when its WebView never initialised
/// (`ExtractException(22, "WebView init fail")`), so the `znc` leg
/// throws and the `eg1` chain falls through to the standalone legs —
/// the original's own next step on a WebView-less host.
pub struct UnavailableWebViewDecipherBridge;

impl WebViewDecipherBridge for UnavailableWebViewDecipherBridge {
    fn is_supported(&self) -> bool {
        false
    }

    fn execute_decipher<'a>(
        &'a self,
        _script: &'a str,
        _function_name: &'a str,
        _input: &'a str,
    ) -> WebViewDecipherFuture<'a> {
        Box::pin(async move { Err(WebViewDecipherException::new("WebView init fail")) })
    }
}

/// Pure builder for the evaluated wrapper `o.ymc.h(script, fnName,
/// args)` builds before `evaluateJavascript` (recovered verbatim from
/// the full-dex deposit of `o/ymc.java`): the script is inlined, the
/// argument is bound as `var params = [<json string>]`, a missing
/// function throws `Error('Function <fn> is not defined')` (the
/// message `ymc.l`'s failure classification matches on), and the
/// result is delivered through `window.JsCallback.onSuccess(…)` /
/// `onError(e.message + ' (行号: ' + e.lineNumber + ')')`.
pub struct WebViewDecipherScript;

impl WebViewDecipherScript {
    pub fn build(script: &str, function_name: &str, input: &str) -> String {
        let mut sb = String::new();
        sb.push_str("(function() {\n");
        sb.push_str(script);
        sb.push('\n');
        sb.push_str("var params = [");
        sb.push_str(&Self::json_encode_string(input));
        sb.push_str("];\n");
        sb.push_str("try {\n");
        sb.push_str("  if (typeof ");
        sb.push_str(function_name);
        sb.push_str(" !== 'function') {\n");
        sb.push_str("    throw new Error('Function ");
        sb.push_str(function_name);
        sb.push_str(" is not defined');\n");
        sb.push_str("  }\n");
        sb.push_str("  var result = ");
        sb.push_str(function_name);
        sb.push_str(".apply(null, params);\n");
        sb.push_str("  window.JsCallback.onSuccess(result.toString());\n");
        sb.push_str("} catch (e) {\n");
        sb.push_str("  window.JsCallback.onError(e.message + ' (行号: ' + e.lineNumber + ')');\n");
        sb.push_str("}\n");
        sb.push_str("})();");
        sb
    }

    /// JSON string-literal encoding (the `JSONArray.toString()`
    /// element shape; `internal` in the Kotlin seams module).
    pub fn json_encode_string(value: &str) -> String {
        let mut sb = String::with_capacity(value.len() + 2);
        sb.push('"');
        for c in value.chars() {
            match c {
                '"' => sb.push_str("\\\""),
                '\\' => sb.push_str("\\\\"),
                '\u{0008}' => sb.push_str("\\b"),
                '\u{000C}' => sb.push_str("\\f"),
                '\n' => sb.push_str("\\n"),
                '\r' => sb.push_str("\\r"),
                '\t' => sb.push_str("\\t"),
                c if (c as u32) < 0x20 => {
                    sb.push_str(&format!("\\u{:04x}", c as u32));
                }
                c => sb.push(c),
            }
        }
        sb.push('"');
        sb
    }
}

// ---------------------------------------------------------------------------
// o.znc — the WebView leg (type "webview"), FIRST in the chain
// ---------------------------------------------------------------------------

/// Mutable znc state (the source's `@Volatile` fields).
#[derive(Default)]
struct ZncState {
    resolved_name: Option<String>,
    url_helper_mode: bool,
}

/// Faithful port of `o.znc` (doc 04 §2.3/§2.4), driven through the
/// [`WebViewDecipherBridge`] seam (the `ymc.i().b(...)` call):
///
///  - Name resolution runs only when no name is cached and the player
///    code is non-empty: first `l9d.b(playerJs)` (the injected legacy
///    resolver), failure-wrapped — ANY failure becomes no result. If
///    that yields nothing, the URL-helper fallback:
///    [`UrlHelperClassExtractor`] (`b.j`) extracts the `g.*` helper
///    class from the known signature; on success the leg caches the
///    literal [`ZncWebViewLeg::DEOBFUSCATE_FUNCTION`] name and marks
///    URL-helper mode.
///  - Script building via `oe8`: plain or URL-helper. When a name is
///    already cached the script is the empty string, exactly as the
///    source (its `strB` stays `""` on the cached path) — the bridge
///    receives it verbatim.
///  - No resolved name → the source's exact parse-failure message.
///  - Execution failure: when [`YmcFailureClassification`] classifies
///    it (`ymc.l`), the cache is cleared via
///    [`ZncWebViewLeg::reset`]; the failure itself is rethrown either
///    way.
///
/// On a WebView-less host the bridge is
/// [`UnavailableWebViewDecipherBridge`], whose calls throw
/// `WebView init fail` exactly as `ymc.b` does without a WebView — so
/// the leg throws and the chain falls through to `vd7`, the
/// original's own next step. The LEG is fully implemented regardless
/// of host; only the bridge is absent on desktop.
pub struct ZncWebViewLeg {
    bridge: Arc<dyn WebViewDecipherBridge>,
    legacy_resolver: Arc<dyn NFunctionNameResolver>,
    state: Mutex<ZncState>,
}

impl ZncWebViewLeg {
    /// `znc.b` field: the literal URL-helper function name.
    pub const DEOBFUSCATE_FUNCTION: &'static str = "__n_deobfuscate";

    /// Leg with the default legacy resolver
    /// ([`PatternNFunctionNameResolver`], as in the Kotlin primary
    /// constructor's default argument).
    pub fn with_default_resolver(bridge: Arc<dyn WebViewDecipherBridge>) -> Self {
        Self::new(bridge, Arc::new(PatternNFunctionNameResolver))
    }

    pub fn new(
        bridge: Arc<dyn WebViewDecipherBridge>,
        legacy_resolver: Arc<dyn NFunctionNameResolver>,
    ) -> Self {
        ZncWebViewLeg {
            bridge,
            legacy_resolver,
            state: Mutex::new(ZncState::default()),
        }
    }

    /// The cached resolved name (`znc.a`, volatile in the source).
    pub fn resolved_name(&self) -> Option<String> {
        self.state
            .lock()
            .expect("znc state poisoned")
            .resolved_name
            .clone()
    }

    /// URL-helper mode flag (`znc.c`, volatile in the source).
    pub fn url_helper_mode(&self) -> bool {
        self.state
            .lock()
            .expect("znc state poisoned")
            .url_helper_mode
    }

    /// `znc.b()`: clear the cached name and the URL-helper flag.
    pub fn reset(&self) {
        let mut state = self.state.lock().expect("znc state poisoned");
        state.resolved_name = None;
        state.url_helper_mode = false;
    }
}

impl NsigSupplierLeg for ZncWebViewLeg {
    fn leg_type(&self) -> &str {
        "webview"
    }

    fn deobfuscate<'a>(
        &'a self,
        input: &'a DeobfuscationInput,
        n_value: &'a str,
    ) -> NsigFuture<'a> {
        Box::pin(async move {
            let player_js = &input.player_code;
            let mut script = String::new();
            let cached = self.resolved_name();
            if cached.as_deref().unwrap_or("").is_empty() && !player_js.is_empty() {
                // l9d.b, Result-wrapped in the source: ANY failure
                // becomes no result.
                let legacy = self
                    .legacy_resolver
                    .resolve(
                        player_js,
                        input
                            .known_signature
                            .as_ref()
                            .map(|s| s.func_name.as_str())
                            .unwrap_or(""),
                    )
                    .ok()
                    .flatten();
                if legacy.as_deref().unwrap_or("").is_empty() {
                    // b.j URL-helper fallback. Its failures propagate,
                    // as in the source (no runCatching here).
                    let helper =
                        UrlHelperClassExtractor::extract(player_js, input.known_signature.as_ref())
                            .map_err(|e| NsigError::player(e.to_string()))?;
                    if let Some(helper) = helper.filter(|h| !h.is_empty()) {
                        let mut state = self.state.lock().expect("znc state poisoned");
                        state.resolved_name = Some(Self::DEOBFUSCATE_FUNCTION.to_string());
                        state.url_helper_mode = true;
                        drop(state);
                        script = Oe8Scripts::url_helper(player_js, &helper);
                    }
                } else {
                    let legacy = legacy.expect("non-empty legacy name checked above");
                    let mut state = self.state.lock().expect("znc state poisoned");
                    state.resolved_name = Some(legacy.clone());
                    drop(state);
                    script = Oe8Scripts::plain(player_js, &legacy);
                }
            }
            let name = self.resolved_name();
            let Some(name) = name.filter(|n| !n.is_empty()) else {
                return Err(NsigError::player(
                    "Parse nFunctionName fail (both legacy and URL helper approaches failed)",
                ));
            };
            match self.bridge.execute_decipher(&script, &name, n_value).await {
                Ok(result) => Ok(result),
                Err(e) => {
                    let error = NsigError::from(e);
                    if YmcFailureClassification::is_cache_clearing_failure(Some(&error)) {
                        self.reset();
                    }
                    Err(error)
                }
            }
        })
    }
}

// ---------------------------------------------------------------------------
// deobfuscation/a — the template the vd7/iz1 legs share
// ---------------------------------------------------------------------------

/// The `deobfuscation/a.b` + `ne8.d` assembly (doc 04 §2.3/§3.1):
///
///  1. `FunctionExtractor.a(candidateSource, name)` extracts the
///     (params, body) parts FROM THE CANDIDATE SOURCE (`l9d.a`'s
///     output), not from the player JS.
///  2. `ne8.d(parts, candidateSource, playerJs)` assembles: the
///     preamble (extracted from the PLAYER JS) is prepended to the
///     candidate source and the guard clause is stripped
///     ([`Ne8Preamble::assemble`]).
///  3. `a.d`'s fallback: ANY exception in the above, or an empty
///     result, yields the candidate source unchanged.
pub struct TemplateScriptAssembly;

impl TemplateScriptAssembly {
    pub fn assemble(name: &str, candidate_source: &str, player_js: &str) -> String {
        let assembled = (|| -> Option<String> {
            let (params, body) =
                NFunctionExtractor::extract_function_parts(candidate_source, name).ok()?;
            Some(Ne8Preamble::assemble(
                &[params, body],
                candidate_source,
                player_js,
            ))
        })();
        match assembled {
            Some(assembled) if !assembled.is_empty() => assembled,
            _ => candidate_source.to_string(),
        }
    }
}

/// The template legs' name-resolution closure (Kotlin: the
/// `(playerJs: String) -> String?` lambda `TemplateNsigLeg` takes;
/// failures are returned, as the source throws).
pub type NsigNameResolverFn = Arc<dyn Fn(&str) -> Result<Option<String>, NsigError> + Send + Sync>;

/// Mutable template-leg state (the source's `a.a` / `a.b` / `a.c`
/// fields).
#[derive(Default)]
struct TemplateState {
    resolved_name: Option<String>,
    assembled_script: Option<String>,
    cached_failure: Option<NsigError>,
}

/// Port of the abstract `deobfuscation/a` template, shared by `vd7`
/// ("new_pipe") and `iz1` ("dlp") — the subclasses differ only in
/// name resolution (`a.c`) and type:
///
///  - Build (once per instance): `name = c(playerJs)`, then
///    `script = a.d(name, l9d.a(playerJs, name), playerJs)` — the
///    candidate source from [`L9dSourceExtraction`] assembled by
///    [`TemplateScriptAssembly`]. A player-JS build failure is cached
///    in the `a.c` field and rethrown on EVERY later call; any other
///    build exception is cached as `"Could not get throttling
///    parameter deobfuscation JavaScript function"` (with the
///    original as cause) and the ORIGINAL exception is rethrown for
///    this call (the source's exact shape).
///  - Execute: `zf5.b(script, name, nValue)` via the `zf5` stage; a
///    failure is wrapped as `"Could not run throttling parameter
///    deobfuscation JavaScript function"` and is NOT cached (the
///    source caches build failures only).
pub struct TemplateNsigLeg {
    leg_type: String,
    zf5: Arc<Zf5Stage>,
    name_resolver: NsigNameResolverFn,
    state: Mutex<TemplateState>,
}

impl TemplateNsigLeg {
    pub fn new(
        leg_type: impl Into<String>,
        zf5: Arc<Zf5Stage>,
        name_resolver: NsigNameResolverFn,
    ) -> Self {
        TemplateNsigLeg {
            leg_type: leg_type.into(),
            zf5,
            name_resolver,
            state: Mutex::new(TemplateState::default()),
        }
    }

    /// The `vd7` ("new_pipe") leg: the injected resolver (`l9d.b` by
    /// default) bound to the located sig function's name, exactly as
    /// `PlayerJsManager.runNsigChain` builds the closure.
    pub fn vd7(
        zf5: Arc<Zf5Stage>,
        resolver: Arc<dyn NFunctionNameResolver>,
        sig_func_name: impl Into<String>,
    ) -> Self {
        let sig_func_name = sig_func_name.into();
        Self::new(
            "new_pipe",
            zf5,
            Arc::new(move |player_js: &str| {
                resolver
                    .resolve(player_js, &sig_func_name)
                    .map_err(NsigError::from)
            }),
        )
    }

    /// The `iz1` ("dlp") leg: its own resolver
    /// ([`DlpNFunctionNameResolver`]).
    pub fn dlp(zf5: Arc<Zf5Stage>) -> Self {
        Self::new(
            "dlp",
            zf5,
            Arc::new(|player_js: &str| {
                DlpNFunctionNameResolver
                    .resolve(player_js, "")
                    .map_err(NsigError::from)
            }),
        )
    }

    /// The resolved function name (`a.a` field), once built.
    pub fn resolved_name(&self) -> Option<String> {
        self.state
            .lock()
            .expect("template state poisoned")
            .resolved_name
            .clone()
    }

    /// The assembled script (`a.b` field), once built.
    pub fn assembled_script(&self) -> Option<String> {
        self.state
            .lock()
            .expect("template state poisoned")
            .assembled_script
            .clone()
    }

    /// `a.c(playerJs)`: this leg's name resolution.
    pub fn resolve_name(&self, player_js: &str) -> Result<Option<String>, NsigError> {
        (self.name_resolver)(player_js)
    }

    fn deobfuscate_sync(
        &self,
        input: &DeobfuscationInput,
        n_value: &str,
    ) -> Result<Option<String>, NsigError> {
        {
            let state = self.state.lock().expect("template state poisoned");
            if let Some(failure) = &state.cached_failure {
                return Err(failure.clone());
            }
        }
        if self.assembled_script().is_none() {
            let built = (|| -> Result<(String, String), NsigError> {
                let name = self.resolve_name(&input.player_code)?.ok_or_else(|| {
                    NsigError::player("n function name resolution returned no name")
                })?;
                // a.a is set before the candidate step, as in the source.
                self.state
                    .lock()
                    .expect("template state poisoned")
                    .resolved_name = Some(name.clone());
                let candidate = L9dSourceExtraction::extract(&input.player_code, &name, &self.zf5)
                    .map_err(|e| match e {
                        // Kotlin distinguishes the two throw types:
                        // PlayerJsException failures are cached
                        // as-is by the caller below; the pattern
                        // exception is the generic leg.
                        crate::decipher_stages::L9dError::Player(p) => NsigError::player(p.message),
                        crate::decipher_stages::L9dError::Pattern(p) => NsigError::other(p.message),
                    })?;
                Ok((
                    name.clone(),
                    TemplateScriptAssembly::assemble(&name, &candidate, &input.player_code),
                ))
            })();
            match built {
                Ok((_name, script)) => {
                    self.state
                        .lock()
                        .expect("template state poisoned")
                        .assembled_script = Some(script);
                }
                Err(e) => {
                    let cached = if e.is_player_js() {
                        e.clone()
                    } else {
                        NsigError::player_with_cause(
                            "Could not get throttling parameter deobfuscation JavaScript function",
                            e.clone(),
                        )
                    };
                    self.state
                        .lock()
                        .expect("template state poisoned")
                        .cached_failure = Some(cached);
                    return Err(e);
                }
            }
        }
        let script = self.assembled_script().expect("script built above");
        let name = self.resolved_name().expect("name resolved above");
        self.zf5.execute(&script, &name, n_value).map_err(|e| {
            NsigError::player_with_cause(
                "Could not run throttling parameter deobfuscation JavaScript function",
                NsigError::other(e.to_string()),
            )
        })
    }
}

impl NsigSupplierLeg for TemplateNsigLeg {
    fn leg_type(&self) -> &str {
        &self.leg_type
    }

    fn deobfuscate<'a>(
        &'a self,
        input: &'a DeobfuscationInput,
        n_value: &'a str,
    ) -> NsigFuture<'a> {
        Box::pin(std::future::ready(self.deobfuscate_sync(input, n_value)))
    }
}

// ---------------------------------------------------------------------------
// o.t2d — the "youtube_js" descramble leg
// ---------------------------------------------------------------------------

/// Mutable descramble-leg state (the source's `t2d.a` / `t2d.b`
/// fields).
#[derive(Default)]
struct DescrambleState {
    assembled_script: Option<String>,
    cached_failure: Option<NsigError>,
}

/// Port of `o.t2d`: builds its script once via [`DescrambleNSig`]
/// (`t2d.b`), caching a build failure in the `t2d.b` field and
/// rethrowing it on later calls; execution is `zf5.b(script,
/// "descramble_nsig", nValue)`, failures wrapped as `"Could not run
/// throttling parameter deobfuscation JavaScript function"` (not
/// cached).
pub struct DescrambleNsigLeg {
    zf5: Arc<Zf5Stage>,
    state: Mutex<DescrambleState>,
}

impl DescrambleNsigLeg {
    pub fn new(zf5: Arc<Zf5Stage>) -> Self {
        DescrambleNsigLeg {
            zf5,
            state: Mutex::new(DescrambleState::default()),
        }
    }

    /// The built descramble script (`t2d.a` field), once built.
    pub fn assembled_script(&self) -> Option<String> {
        self.state
            .lock()
            .expect("descramble state poisoned")
            .assembled_script
            .clone()
    }

    fn deobfuscate_sync(
        &self,
        input: &DeobfuscationInput,
        n_value: &str,
    ) -> Result<Option<String>, NsigError> {
        {
            let state = self.state.lock().expect("descramble state poisoned");
            if let Some(failure) = &state.cached_failure {
                return Err(failure.clone());
            }
        }
        if self.assembled_script().is_none() {
            match DescrambleNSig::extract_script(&input.player_code) {
                Ok(script) => {
                    self.state
                        .lock()
                        .expect("descramble state poisoned")
                        .assembled_script = Some(script);
                }
                Err(e) => {
                    let error = NsigError::from(e);
                    let cached = if error.is_player_js() {
                        error.clone()
                    } else {
                        NsigError::player_with_cause(
                            "Could not get throttling parameter deobfuscation JavaScript function",
                            error.clone(),
                        )
                    };
                    self.state
                        .lock()
                        .expect("descramble state poisoned")
                        .cached_failure = Some(cached);
                    return Err(error);
                }
            }
        }
        let script = self.assembled_script().expect("script built above");
        self.zf5
            .execute(&script, DescrambleNSig::FUNCTION_NAME, n_value)
            .map_err(|e| {
                NsigError::player_with_cause(
                    "Could not run throttling parameter deobfuscation JavaScript function",
                    NsigError::other(e.to_string()),
                )
            })
    }
}

impl NsigSupplierLeg for DescrambleNsigLeg {
    fn leg_type(&self) -> &str {
        "youtube_js"
    }

    fn deobfuscate<'a>(
        &'a self,
        input: &'a DeobfuscationInput,
        n_value: &'a str,
    ) -> NsigFuture<'a> {
        Box::pin(std::future::ready(self.deobfuscate_sync(input, n_value)))
    }
}

// ---------------------------------------------------------------------------
// o.ne8 — preamble extraction + script assembly (doc 04 §3.1)
// ---------------------------------------------------------------------------

/// `ne8.a` result: (code, name, value) — extraction returns `None`
/// when no preamble matches (the Kotlin fields are all null then).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preamble {
    pub code: String,
    pub name: String,
    pub value: String,
}

/// Port of `o.ne8`: `c()` picks pattern `a` on SDK >= 26 (named
/// groups) and `b` below it; desktop takes the `a` branch (documented
/// modern analogue). `d()` is the script assembler used by the
/// `deobfuscation/a` template: prepend the preamble statement (the
/// n/sig functions index into its array), then strip the player's
/// guard clause so the extracted function does not early-return in
/// the standalone engine.
///
/// PATTERN_A, verbatim (named groups q1/code/name/value/q2/q3/q4):
/// `(?x)(?<q1>["'])use\s+strict\k<q1>;\s*(?<code>var\s+(?<name>
/// [a-zA-Z0-9_$]+)\s*=\s*(?<value>(?<q2>["'])((?:(?!\k<q2>).|\\.)+)
/// \k<q2>\.split\((?<q3>["'])((?:(?!\k<q3>).)+)\k<q3>\)|\[\s*(?:(?<q4>
/// ["'])(?:(?!\k<q4>).|\\.)*\k<q4>\s*,?\s*)+]))[;,]`
/// The Rust `regex` crate has neither backreferences nor lookahead,
/// so the pattern is implemented below as a scanner over the exact
/// same grammar: candidate starts are the quote characters `q1` can
/// match, tried left to right (the source's `find()` order).
pub struct Ne8Preamble;

impl Ne8Preamble {
    /// `ne8.c(js)` (SDK >= 26 branch): the preamble statement, or
    /// `None`.
    pub fn extract(js: &str) -> Option<Preamble> {
        let chars: Vec<char> = js.chars().collect();
        for start in 0..chars.len() {
            if chars[start] != '"' && chars[start] != '\'' {
                continue;
            }
            if let Some(preamble) = Self::parse_at(&chars, start) {
                return Some(preamble);
            }
        }
        None
    }

    /// One PATTERN_A match attempt anchored at `start` (which holds
    /// the q1 quote character).
    fn parse_at(chars: &[char], start: usize) -> Option<Preamble> {
        let q1 = chars[start];
        let mut pos = start + 1;
        // use\s+strict\k<q1>;
        pos = expect_literal(chars, pos, "use")?;
        pos = expect_js_whitespace_plus(chars, pos)?;
        pos = expect_literal(chars, pos, "strict")?;
        if chars.get(pos) != Some(&q1) {
            return None;
        }
        pos += 1;
        if chars.get(pos) != Some(&';') {
            return None;
        }
        pos += 1;
        pos = skip_js_whitespace(chars, pos);
        // (?<code>var\s+(?<name>…)\s*=\s*(?<value>…))
        let code_start = pos;
        pos = expect_literal(chars, pos, "var")?;
        pos = expect_js_whitespace_plus(chars, pos)?;
        let name_start = pos;
        while pos < chars.len() && is_js_ident_char(chars[pos]) {
            pos += 1;
        }
        if pos == name_start {
            return None;
        }
        let name: String = chars[name_start..pos].iter().collect();
        pos = skip_js_whitespace(chars, pos);
        if chars.get(pos) != Some(&'=') {
            return None;
        }
        pos += 1;
        pos = skip_js_whitespace(chars, pos);
        let value_start = pos;
        pos = Self::parse_value(chars, pos)?;
        let value_end = pos;
        // [;,]
        match chars.get(pos) {
            Some(';') | Some(',') => {}
            _ => return None,
        }
        let code: String = chars[code_start..value_end].iter().collect();
        let value: String = chars[value_start..value_end].iter().collect();
        Some(Preamble { code, name, value })
    }

    /// The `value` alternation: a quoted string followed by
    /// `.split(<quoted>)`, or an array of quoted strings.
    fn parse_value(chars: &[char], start: usize) -> Option<usize> {
        match chars.get(start) {
            Some('[') => Self::parse_array_value(chars, start),
            Some('"') | Some('\'') => Self::parse_split_value(chars, start),
            _ => None,
        }
    }

    /// `q2 ((?:(?!q2).|\\.)+) q2 \.split\( q3 ((?:(?!q3).)+) q3 \)`:
    /// the first string's content is one or more items, each an
    /// escaped char or a char other than the quote; the split
    /// argument's content is one or more chars other than its quote
    /// (no escape alternative in the source pattern).
    fn parse_split_value(chars: &[char], start: usize) -> Option<usize> {
        let q2 = chars[start];
        let mut pos = start + 1;
        let mut items = 0usize;
        loop {
            let c = *chars.get(pos)?;
            if c == q2 {
                pos += 1;
                break;
            }
            if c == '\\' {
                // `\\.` — the dot excludes line terminators.
                let next = *chars.get(pos + 1)?;
                if is_line_terminator(next) {
                    return None;
                }
                pos += 2;
            } else {
                if is_line_terminator(c) {
                    return None;
                }
                pos += 1;
            }
            items += 1;
        }
        if items == 0 {
            return None;
        }
        pos = expect_literal(chars, pos, ".split(")?;
        let q3 = *chars.get(pos)?;
        if q3 != '"' && q3 != '\'' {
            return None;
        }
        pos += 1;
        let arg_start = pos;
        while pos < chars.len() && chars[pos] != q3 && !is_line_terminator(chars[pos]) {
            pos += 1;
        }
        if pos == arg_start || chars.get(pos) != Some(&q3) {
            return None;
        }
        pos += 1;
        if chars.get(pos) != Some(&')') {
            return None;
        }
        Some(pos + 1)
    }

    /// `\[\s*(?:q4 ((?:(?!q4).|\\.)*) q4 \s*,?\s*)+\]`: one or more
    /// quoted elements (content may be empty), each followed by
    /// optional whitespace, an optional comma and optional
    /// whitespace.
    fn parse_array_value(chars: &[char], start: usize) -> Option<usize> {
        let mut pos = start + 1; // consume '['
        pos = skip_js_whitespace(chars, pos);
        let mut elements = 0usize;
        loop {
            let q4 = *chars.get(pos)?;
            if q4 != '"' && q4 != '\'' {
                return None;
            }
            pos += 1;
            loop {
                let c = *chars.get(pos)?;
                if c == q4 {
                    pos += 1;
                    break;
                }
                if c == '\\' {
                    let next = *chars.get(pos + 1)?;
                    if is_line_terminator(next) {
                        return None;
                    }
                    pos += 2;
                } else {
                    if is_line_terminator(c) {
                        return None;
                    }
                    pos += 1;
                }
            }
            elements += 1;
            pos = skip_js_whitespace(chars, pos);
            if chars.get(pos) == Some(&',') {
                pos += 1;
                pos = skip_js_whitespace(chars, pos);
            }
            if chars.get(pos) == Some(&']') {
                return if elements > 0 { Some(pos + 1) } else { None };
            }
            // No comma and no ']': another element must follow
            // directly (the pattern's `\s*` already consumed).
            if chars.get(pos) != Some(&'"') && chars.get(pos) != Some(&'\'') {
                return None;
            }
        }
    }

    /// `ne8.d(funcParts, assembled, playerJs)`: prepend the preamble
    /// (when one is present) and strip the guard statement
    /// `; if (typeof <ident> === "undefined" | <preambleName>[<digits>])
    /// return <funcParts[0]>;`. `func_parts` mirrors
    /// FunctionExtractor.a's array; element 0 is the params string,
    /// which the source quotes VERBATIM as the guard's return
    /// expression (`Pattern.quote(list.get(0))`).
    pub fn assemble(func_parts: &[String], assembled: &str, js: &str) -> String {
        let mut script = assembled.to_string();
        let preamble = Self::extract(js);
        if let Some(preamble) = &preamble {
            script = format!("{}; {}", preamble.code, script);
        }
        let first_part = func_parts.first().map(|p| p.trim()).unwrap_or("");
        if !first_part.is_empty() {
            let undefined_alt = r#"(?:"undefined"|'undefined')"#;
            let alt = match &preamble {
                Some(preamble) => format!(
                    "(?:{}|{}\\[\\d+\\])",
                    undefined_alt,
                    regex::escape(&preamble.name)
                ),
                None => undefined_alt.to_string(),
            };
            let guard = Regex::new(&format!(
                ";\\s*if\\s*\\(\\s*typeof\\s+[a-zA-Z0-9_$]+\\s*===?\\s*{}\\s*\\)\\s*return\\s+{};",
                alt,
                regex::escape(first_part)
            ))
            .expect("ne8 guard pattern is valid");
            script = guard.replace_all(&script, ";").into_owned();
        }
        script
    }
}

/// Java regex `\s`: `[ \t\n\x0B\f\r]`.
fn is_js_whitespace(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\u{000B}' | '\u{000C}' | '\r')
}

fn skip_js_whitespace(chars: &[char], mut pos: usize) -> usize {
    while pos < chars.len() && is_js_whitespace(chars[pos]) {
        pos += 1;
    }
    pos
}

/// `\s+`: at least one whitespace char; returns the position after
/// the run, or `None`.
fn expect_js_whitespace_plus(chars: &[char], pos: usize) -> Option<usize> {
    if pos >= chars.len() || !is_js_whitespace(chars[pos]) {
        return None;
    }
    Some(skip_js_whitespace(chars, pos))
}

fn expect_literal(chars: &[char], pos: usize, literal: &str) -> Option<usize> {
    let literal: Vec<char> = literal.chars().collect();
    if pos + literal.len() > chars.len() {
        return None;
    }
    if chars[pos..pos + literal.len()] == literal[..] {
        Some(pos + literal.len())
    } else {
        None
    }
}

/// The PATTERN_A name class `[a-zA-Z0-9_$]`.
fn is_js_ident_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '$'
}

/// Java regex `.` line terminators.
fn is_line_terminator(c: char) -> bool {
    matches!(c, '\n' | '\r' | '\u{2028}' | '\u{2029}')
}

// ---------------------------------------------------------------------------
// o.iz1 — the "dlp" supplier's name resolver (doc 04 §2.3)
// ---------------------------------------------------------------------------

/// The `iz1.d` / `iz1.e` patterns, transcribed with the backreference
/// groups expanded (see the module doc): group 1 = `stridx`, group 2
/// = the text `(\1)` pinned (must EQUAL group 1), group 3 = `var`,
/// group 4 = `nfunc`, group 5 = `idx`; PATTERN_E adds group 6 = the
/// text `(\3)` pinned (must EQUAL group 3, `var`).
fn dlp_pattern_d() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r#"(?s)(?:\.get\("n"\)\)&&\(b=|(?:b=String\.fromCharCode\(110\)|([a-zA-Z0-9_$.]+)&&\(b="nn"\[\+([a-zA-Z0-9_$.]+)\])(?:,[a-zA-Z0-9_$]+\(a\))?,c=a\.(?:get\(b\)|[a-zA-Z0-9_$]+\[b\]\|\|null)\)&&\(c=|\b([a-zA-Z0-9_$]+)=)([a-zA-Z0-9_$]+)(?:\[(\d+)\])?\([a-zA-Z]\)"#,
        )
        .expect("static dlp pattern d")
    })
}

fn dlp_pattern_e() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(
            r#"(?s)(?:\.get\("n"\)\)&&\(b=|(?:b=String\.fromCharCode\(110\)|([a-zA-Z0-9_$.]+)&&\(b="nn"\[\+([a-zA-Z0-9_$.]+)\])(?:,[a-zA-Z0-9_$]+\(a\))?,c=a\.(?:get\(b\)|[a-zA-Z0-9_$]+\[b\]\|\|null)\)&&\(c=|\b([a-zA-Z0-9_$]+)=)([a-zA-Z0-9_$]+)(?:\[(\d+)\])?\([a-zA-Z]\)(,[a-zA-Z0-9_$]+\.set\((?:"n+"|[a-zA-Z0-9_$]+)\,([a-zA-Z0-9_$]+)\))"#,
        )
        .expect("static dlp pattern e")
    })
}

/// `iz1.f`'s head pattern (PATTERN_F up to the opening brace); the
/// tempered body + `return … _w8_ …` tail is scanned manually.
fn dlp_pattern_f_head() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r";\s*([a-zA-Z0-9_$]+)\s*=\s*function\([a-zA-Z0-9_$]+\)\s*\{")
            .expect("static dlp pattern f head")
    })
}

/// PATTERN_F's tail, verbatim from the source pattern after the
/// tempered body: `return\s*["'][\w-]+_w8_["']\s*\+\s*[a-zA-Z0-9_$]+`
/// (DOTALL in the source; the tail itself spans no newlines via `.`,
/// so no flag is needed).
fn dlp_pattern_f_tail() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r#"return\s*["'][\w-]+_w8_["']\s*\+\s*[a-zA-Z0-9_$]+"#)
            .expect("static dlp pattern f tail")
    })
}

/// True iff a PATTERN_D capture satisfies the `(\1)` backreference:
/// group 2 (the bracket index text) equals group 1 (`stridx`) when
/// the stridx alternative matched.
fn dlp_backref_1_satisfied(caps: &regex::Captures<'_>) -> bool {
    match (caps.get(1), caps.get(2)) {
        (Some(stridx), Some(index)) => stridx.as_str() == index.as_str(),
        (None, None) => true,
        _ => false,
    }
}

/// Port of `o.iz1`'s name resolution (`c()` = `e()`): on SDK >= 26
/// the `f()` pattern stage runs first (gated by the same legacy
/// markers as `l9d.d`, via
/// [`PatternNFunctionNameResolver::has_legacy_marker`]); any failure
/// falls back to `h()` (the `_w8_` pattern). An `f()` result with an
/// array index is resolved through the `var <name> = [ … ]` literal.
/// Desktop takes the SDK >= 26 branch unconditionally (the original's
/// `g()` gate).
pub struct DlpNFunctionNameResolver;

impl DlpNFunctionNameResolver {
    /// iz1.g: f() on SDK >= 26, h() on any failure.
    fn g(js: &str) -> Result<(String, i64), PlayerJsException> {
        Self::f(js).or_else(|_| Self::h(js))
    }

    /// The array-index half of iz1.e: resolve `name[index]` through
    /// the `var <name> = [ … ]` literal (Kotlin:
    /// `Json.parseToJsonElement(…).jsonArray`, element
    /// `jsonPrimitive.contentOrNull` — null only for JsonNull;
    /// strings give their content, numbers/bools their literal
    /// text). Parse failure, a non-array literal and a missing/null
    /// element all fail with the source's exact message (the cause
    /// the source attaches is dropped per the crate's
    /// [`PlayerJsException`] convention).
    fn resolve_indexed(js: &str, name: &str, index: i64) -> Result<String, PlayerJsException> {
        let array_pattern_text = format!(r"var {}\s*=\s*(\[.+?])\s*[,;]", regex::escape(name));
        let array_pattern = Regex::new(&array_pattern_text).expect("dlp array pattern is valid");
        let array_match = array_pattern
            .captures(js)
            .ok_or_else(|| PlayerJsException::new("dlp function name not found!"))?;
        let parsed: Value = serde_json::from_str(&array_match[1])
            .map_err(|_| PlayerJsException::new("dlp function name not found!"))?;
        let elements = parsed
            .as_array()
            .ok_or_else(|| PlayerJsException::new("dlp function name not found!"))?;
        match elements.get(index as usize) {
            Some(Value::Null) | None => Err(PlayerJsException::new("dlp function name not found!")),
            Some(Value::String(s)) => Ok(s.clone()),
            Some(other) => Ok(other.to_string()),
        }
    }

    /// iz1.f: the two-pattern stage (legacy-marker gated).
    fn f(js: &str) -> Result<(String, i64), PlayerJsException> {
        if !PatternNFunctionNameResolver::has_legacy_marker(js) {
            return Err(PlayerJsException::new(
                "skip dlp n function patterns: legacy markers absent in player code",
            ));
        }
        let mut found_name: Option<String> = None;
        let mut found_idx: Option<String> = None;
        for caps in dlp_pattern_d().captures_iter(js) {
            if !dlp_backref_1_satisfied(&caps) {
                continue;
            }
            let var_group = caps.get(3).map(|g| g.as_str());
            let nfunc = caps.get(4).map(|g| g.as_str().to_string());
            let idx = caps.get(5).map(|g| g.as_str().to_string());
            if var_group.unwrap_or("").is_empty() {
                found_name = nfunc;
                found_idx = idx;
                break;
            }
            let whole = caps.get(0).expect("captures have group 0");
            let end = whole.end();
            let Some(close_rel) = js[end..].find("};") else {
                // The source's substring() throws here; g() falls back to h().
                return Err(PlayerJsException::new(
                    "dlp pattern stage substring failure",
                ));
            };
            let close = end + close_rel;
            let haystack = format!("{}{}", whole.as_str(), &js[end..close]);
            let m2 = dlp_pattern_e().captures_iter(&haystack).find(|c| {
                dlp_backref_1_satisfied(c)
                    && match (c.get(3), c.get(6)) {
                        (Some(var), Some(back)) => var.as_str() == back.as_str(),
                        _ => false,
                    }
            });
            if let Some(m2) = m2 {
                found_name = m2.get(4).map(|g| g.as_str().to_string());
                found_idx = m2.get(5).map(|g| g.as_str().to_string());
                break;
            }
            found_idx = idx;
        }
        let index: i64 = found_idx
            .as_deref()
            .and_then(|s| s.parse().ok())
            .unwrap_or(-1);
        match found_name.filter(|n| !n.is_empty()) {
            Some(name) => Ok((name, index)),
            None => Err(PlayerJsException::new("function name first match fail")),
        }
    }

    /// iz1.h: the `_w8_` fallback pattern (PATTERN_F). The tempered
    /// body condition — no `};` anywhere in the lazily consumed body
    /// — is checked explicitly per candidate `return` tail.
    fn h(js: &str) -> Result<(String, i64), PlayerJsException> {
        for head in dlp_pattern_f_head().captures_iter(js) {
            let head_end = head.get(0).expect("captures have group 0").end();
            for tail in dlp_pattern_f_tail().find_iter(&js[head_end..]) {
                let body = &js[head_end..head_end + tail.start()];
                if !body.is_empty() && !body.contains("};") {
                    return Ok((head[1].to_string(), -1));
                }
            }
        }
        Err(PlayerJsException::new("dlp fallback n function find fail"))
    }
}

impl NFunctionNameResolver for DlpNFunctionNameResolver {
    fn resolve(&self, js: &str, _sig_func_name: &str) -> Result<Option<String>, PlayerJsException> {
        // iz1.e: g() first; an indexed result resolves through the
        // `var <name> = [ … ]` literal.
        let (name, index) = Self::g(js)?;
        if index < 0 {
            return Ok(Some(name));
        }
        Self::resolve_indexed(js, &name, index).map(Some)
    }
}

// ---------------------------------------------------------------------------
// o.t2d — the "youtube_js" supplier's descramble script (doc 04 §2.3)
// ---------------------------------------------------------------------------

/// Port of `o.t2d.b`: extract the split/join descramble body and wrap
/// it as `descramble_nsig=function(a){var <body>;`. The supplier
/// executes it on the standalone engine under the fixed name
/// `descramble_nsig`.
pub struct DescrambleNSig;

impl DescrambleNSig {
    pub const FUNCTION_NAME: &'static str = "descramble_nsig";

    /// t2d.c, verbatim (DOTALL = Java flag 32, the `(?s)` prefix
    /// here).
    fn pattern_c() -> &'static Regex {
        static PATTERN: OnceLock<Regex> = OnceLock::new();
        PATTERN.get_or_init(|| {
            Regex::new(
                r#"(?s)b=(?:a\.split\(|String\.prototype\.split\.call\(a,)\n?(?:""|\("",""\)|a\.slice\(0,0\))\).*?\}return (?:b\.join\(|Array\.prototype\.join\.call\(b,)\n?(?:""|\("",""\))\)\}"#,
            )
            .expect("static t2d pattern c")
        })
    }

    /// The ready-to-run script, or the source's exact failure.
    pub fn extract_script(js: &str) -> Result<String, PlayerJsException> {
        let m = Self::pattern_c().find(js).ok_or_else(|| {
            PlayerJsException::new("Failed to extract n-token decipher algorithm")
        })?;
        Ok(format!("descramble_nsig=function(a){{var {};", m.as_str()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_engine::{JsEngine, JsEngineException, JsValue};
    use crate::signature::SigArg;
    use std::sync::atomic::{AtomicUsize, Ordering};

    // ------------------------------------------------------------------
    // Test doubles
    // ------------------------------------------------------------------

    /// Engine that records scripts and returns a fixed transform
    /// (the K82 RecordingEngine). `compile` keeps the JsEngine trait
    /// default (the no-op), as the Kotlin fake does not override the
    /// compile step either.
    struct RecordingEngine {
        scripts: Mutex<Vec<(String, String)>>,
        result: Option<String>,
    }

    impl RecordingEngine {
        fn new() -> Self {
            RecordingEngine {
                scripts: Mutex::new(Vec::new()),
                result: Some("OUT".to_string()),
            }
        }
    }

    impl JsEngine for RecordingEngine {
        fn evaluate(&self, _script: &str) -> Result<Option<JsValue>, JsEngineException> {
            Ok(None)
        }

        fn call_function(
            &self,
            script: &str,
            function_name: &str,
            _arg: &str,
        ) -> Result<Option<String>, JsEngineException> {
            self.scripts
                .lock()
                .expect("scripts poisoned")
                .push((script.to_string(), function_name.to_string()));
            Ok(self.result.clone())
        }
    }

    fn zf5_with(engine: Arc<dyn JsEngine>) -> Arc<Zf5Stage> {
        Arc::new(Zf5Stage::new(engine))
    }

    /// The scriptable behaviour of [`FakeDecipherBridge`] (factored
    /// out for clippy's type-complexity gate).
    type BridgeBehaviour = Box<
        dyn Fn(&str, &str, &str) -> Result<Option<String>, WebViewDecipherException> + Send + Sync,
    >;

    /// Records every bridge call; behaviour is scriptable per test
    /// (the K82 FakeDecipherBridge).
    struct FakeDecipherBridge {
        calls: Mutex<Vec<(String, String, String)>>,
        behaviour: BridgeBehaviour,
    }

    impl FakeDecipherBridge {
        fn returning() -> Self {
            FakeDecipherBridge {
                calls: Mutex::new(Vec::new()),
                behaviour: Box::new(|_, _, _| Ok(Some("WV-OUT".to_string()))),
            }
        }

        fn failing(
            behaviour: impl Fn(&str, &str, &str) -> Result<Option<String>, WebViewDecipherException>
                + Send
                + Sync
                + 'static,
        ) -> Self {
            FakeDecipherBridge {
                calls: Mutex::new(Vec::new()),
                behaviour: Box::new(behaviour),
            }
        }
    }

    impl WebViewDecipherBridge for FakeDecipherBridge {
        fn is_supported(&self) -> bool {
            true
        }

        fn execute_decipher<'a>(
            &'a self,
            script: &'a str,
            function_name: &'a str,
            input: &'a str,
        ) -> WebViewDecipherFuture<'a> {
            Box::pin(async move {
                self.calls.lock().expect("calls poisoned").push((
                    script.to_string(),
                    function_name.to_string(),
                    input.to_string(),
                ));
                (self.behaviour)(script, function_name, input)
            })
        }
    }

    fn resolver_returning(name: Option<&str>) -> Arc<dyn NFunctionNameResolver> {
        let name = name.map(str::to_string);
        Arc::new(move |_: &str, _: &str| name.clone())
    }

    const PLAIN_PLAYER_JS: &str = "var NF=function(a){return a};var tail=1;})(_yt_player);";
    const URL_HELPER_JS: &str =
        "var AB=function(a,b,c){var d=new g.Wx(a,true);d.set(\"alr\",\"yes\");return d};";

    // ------------------------------------------------------------------
    // Template legs — recovered a.a() pipeline + a.c failure caching
    // (K82ChainStagesTests, chain parts)
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn template_leg_runs_recovered_pipeline_shape() {
        // Player JS carries a ne8 preamble; the assembled script must
        // be preamble + the l9d.a candidate (NOT a rebuilt definition).
        let js = "\"use strict\"; var AB = \"p,q\".split(\",\");\
                  var NF=function(a){return a};";
        let engine = Arc::new(RecordingEngine::new());
        let leg = TemplateNsigLeg::new(
            "new_pipe",
            zf5_with(engine.clone()),
            Arc::new(|_: &str| Ok(Some("NF".to_string()))),
        );
        let out = leg
            .deobfuscate(
                &DeobfuscationInput {
                    player_code: js.to_string(),
                    known_signature: None,
                },
                "in",
            )
            .await
            .expect("leg succeeds");
        assert_eq!(Some("OUT".to_string()), out);
        let scripts = engine.scripts.lock().expect("scripts poisoned");
        assert_eq!(1, scripts.len());
        let script = &scripts[0].0;
        assert!(
            script.starts_with("var AB = \"p,q\".split(\",\"); NF=function(a){return a};"),
            "script: {script}"
        );
        assert_eq!(Some("NF".to_string()), leg.resolved_name());
        assert_eq!(Some(script.clone()), leg.assembled_script());
    }

    #[test]
    fn template_assembly_falls_back_to_candidate_on_extraction_failure() {
        // The candidate is the l9d.f shape ("function NF…"), which
        // FunctionExtractor.a cannot match — a.d returns the candidate.
        let candidate = "function NF(a){b=a.split(\"\");return b.join(\"\");}";
        assert_eq!(
            candidate,
            TemplateScriptAssembly::assemble("NF", candidate, "var x=1;")
        );
    }

    #[tokio::test]
    async fn template_leg_caches_build_failure_and_rethrows() {
        let calls = Arc::new(AtomicUsize::new(0));
        let calls_in_resolver = calls.clone();
        let leg = TemplateNsigLeg::new(
            "new_pipe",
            zf5_with(Arc::new(RecordingEngine::new())),
            Arc::new(move |_: &str| {
                calls_in_resolver.fetch_add(1, Ordering::SeqCst);
                Err(NsigError::player("resolve-boom"))
            }),
        );
        let input = DeobfuscationInput {
            player_code: "var x=1;".to_string(),
            known_signature: None,
        };
        let first = leg.deobfuscate(&input, "v").await.expect_err("first fails");
        let second = leg
            .deobfuscate(&input, "v")
            .await
            .expect_err("second fails");
        // Kotlin asserts assertSame; the Rust value equality + the
        // call count pin the same caching behaviour.
        assert_eq!(NsigError::player("resolve-boom"), first);
        assert_eq!(first, second);
        assert_eq!(
            1,
            calls.load(Ordering::SeqCst),
            "resolver must run once; the failure is cached (a.c)"
        );
    }

    #[tokio::test]
    async fn template_leg_wraps_generic_build_failure_but_rethrows_original() {
        let leg = TemplateNsigLeg::new(
            "dlp",
            zf5_with(Arc::new(RecordingEngine::new())),
            Arc::new(|_: &str| Err(NsigError::other("generic-build"))),
        );
        let input = DeobfuscationInput {
            player_code: "var x=1;".to_string(),
            known_signature: None,
        };
        let first = leg.deobfuscate(&input, "v").await.expect_err("first fails");
        assert_eq!(NsigError::other("generic-build"), first);
        // Later calls rethrow the CACHED player-JS wrap (a.c).
        let second = leg
            .deobfuscate(&input, "v")
            .await
            .expect_err("second fails");
        assert_eq!(
            NsigError::player_with_cause(
                "Could not get throttling parameter deobfuscation JavaScript function",
                NsigError::other("generic-build"),
            ),
            second
        );
    }

    #[tokio::test]
    async fn descramble_leg_caches_build_failure() {
        let leg = DescrambleNsigLeg::new(zf5_with(Arc::new(RecordingEngine::new())));
        let input = DeobfuscationInput {
            player_code: "no descramble body here".to_string(),
            known_signature: None,
        };
        let first = leg.deobfuscate(&input, "v").await.expect_err("first fails");
        let second = leg
            .deobfuscate(&input, "v")
            .await
            .expect_err("second fails");
        assert_eq!(
            "Failed to extract n-token decipher algorithm",
            first.message
        );
        assert_eq!(first, second);
    }

    #[test]
    fn descramble_extract_script_wraps_body_verbatim() {
        let js = "b=a.split(\"\");b.reverse();}return b.join(\"\")}";
        assert_eq!(
            "descramble_nsig=function(a){var b=a.split(\"\");b.reverse();}return b.join(\"\")};",
            DescrambleNSig::extract_script(js).expect("extract succeeds")
        );
    }

    #[tokio::test]
    async fn descramble_leg_executes_under_fixed_name() {
        let engine = Arc::new(RecordingEngine::new());
        let leg = DescrambleNsigLeg::new(zf5_with(engine.clone()));
        let input = DeobfuscationInput {
            player_code: "b=a.split(\"\");}return b.join(\"\")}".to_string(),
            known_signature: None,
        };
        let out = leg.deobfuscate(&input, "v").await.expect("leg succeeds");
        assert_eq!(Some("OUT".to_string()), out);
        let scripts = engine.scripts.lock().expect("scripts poisoned");
        assert_eq!("descramble_nsig", scripts[0].1);
    }

    // ------------------------------------------------------------------
    // znc — the WebView leg against a FAKE bridge (K82)
    // ------------------------------------------------------------------

    #[tokio::test]
    async fn znc_plain_path_builds_oe8a_script_and_caches_name() {
        let bridge = Arc::new(FakeDecipherBridge::returning());
        let leg = ZncWebViewLeg::new(bridge.clone(), resolver_returning(Some("NF")));
        let input = DeobfuscationInput {
            player_code: PLAIN_PLAYER_JS.to_string(),
            known_signature: None,
        };

        assert_eq!(
            Some("WV-OUT".to_string()),
            leg.deobfuscate(&input, "n1").await.expect("leg succeeds")
        );
        {
            let calls = bridge.calls.lock().expect("calls poisoned");
            assert_eq!(1, calls.len());
            assert_eq!(
                "var NF=function(a){return a};var tail=1;window.NF=NF;})(_yt_player);",
                calls[0].0
            );
            assert_eq!("NF", calls[0].1);
            assert_eq!("n1", calls[0].2);
        }
        assert_eq!(Some("NF".to_string()), leg.resolved_name());
        assert!(!leg.url_helper_mode());

        // Cached name: the second call passes the EMPTY script, as
        // znc does (its strB stays "" on the cached path).
        assert_eq!(
            Some("WV-OUT".to_string()),
            leg.deobfuscate(&input, "n2").await.expect("leg succeeds")
        );
        let calls = bridge.calls.lock().expect("calls poisoned");
        assert_eq!("", calls[1].0);
        assert_eq!("NF", calls[1].1);
    }

    #[tokio::test]
    async fn znc_url_helper_fallback_builds_oe8b_script() {
        let bridge = Arc::new(FakeDecipherBridge::returning());
        // Legacy resolver yields nothing → b.j URL-helper fallback.
        let leg = ZncWebViewLeg::new(bridge.clone(), resolver_returning(None));
        let js = format!("{URL_HELPER_JS}}})(_yt_player);");
        let sig = JsFuncSignature {
            func_name: "AB".to_string(),
            args: vec![SigArg::UrlHelper],
        };
        let out = leg
            .deobfuscate(
                &DeobfuscationInput {
                    player_code: js,
                    known_signature: Some(sig),
                },
                "n1",
            )
            .await
            .expect("leg succeeds");
        assert_eq!(Some("WV-OUT".to_string()), out);
        let calls = bridge.calls.lock().expect("calls poisoned");
        let call = calls.first().expect("one bridge call");
        assert_eq!("__n_deobfuscate", call.1);
        assert!(
            call.0.contains("window.__n_deobfuscate=function(input){"),
            "script: {}",
            call.0
        );
        assert!(
            call.0.contains("var h=new g.Wx(url,true);"),
            "script: {}",
            call.0
        );
        assert_eq!(Some("__n_deobfuscate".to_string()), leg.resolved_name());
        assert!(leg.url_helper_mode());
    }

    #[tokio::test]
    async fn znc_both_approaches_fail_throws_parse_fail() {
        let leg = ZncWebViewLeg::new(
            Arc::new(FakeDecipherBridge::returning()),
            resolver_returning(None),
        );
        let e = leg
            .deobfuscate(
                &DeobfuscationInput {
                    player_code: "var x=1;".to_string(),
                    known_signature: None,
                },
                "n1",
            )
            .await
            .expect_err("leg fails");
        assert_eq!(
            "Parse nFunctionName fail (both legacy and URL helper approaches failed)",
            e.message
        );
        assert!(e.is_player_js());
    }

    #[tokio::test]
    async fn znc_ymc_classified_failure_clears_cache() {
        let bridge = Arc::new(FakeDecipherBridge::failing(|_, _, _| {
            Err(WebViewDecipherException::new(
                "JavaScript execute error: Function NF is not defined (行号: 3)",
            ))
        }));
        let leg = ZncWebViewLeg::new(bridge, resolver_returning(Some("NF")));
        let input = DeobfuscationInput {
            player_code: PLAIN_PLAYER_JS.to_string(),
            known_signature: None,
        };
        let e = leg.deobfuscate(&input, "n1").await.expect_err("leg fails");
        assert_eq!(
            "JavaScript execute error: Function NF is not defined (行号: 3)",
            e.message
        );
        assert_eq!(None, leg.resolved_name());
        assert!(!leg.url_helper_mode());
    }

    #[tokio::test]
    async fn znc_unclassified_failure_keeps_cache() {
        let bridge = Arc::new(FakeDecipherBridge::failing(|_, _, _| {
            Err(WebViewDecipherException::new("JavaScript execute timeout"))
        }));
        let leg = ZncWebViewLeg::new(bridge, resolver_returning(Some("NF")));
        let input = DeobfuscationInput {
            player_code: PLAIN_PLAYER_JS.to_string(),
            known_signature: None,
        };
        leg.deobfuscate(&input, "n1").await.expect_err("leg fails");
        assert_eq!(Some("NF".to_string()), leg.resolved_name());
    }

    #[tokio::test]
    async fn unavailable_bridge_is_the_honest_desktop_absence() {
        let bridge = UnavailableWebViewDecipherBridge;
        assert!(!bridge.is_supported());
        let e = bridge
            .execute_decipher("s", "NF", "v")
            .await
            .expect_err("no WebView on desktop");
        assert_eq!("WebView init fail", e.message);
    }

    #[test]
    fn ymc_classification_walks_cause_chain_up_to_16() {
        // 20 wraps around the matching message: beyond the 16-link
        // walk, so NOT cache-clearing.
        let mut deep = NsigError::other("Function NF is not defined");
        for _ in 0..20 {
            deep = NsigError::other_with_cause("wrap", deep);
        }
        assert!(!YmcFailureClassification::is_cache_clearing_failure(Some(
            &deep
        )));
        let shallow =
            NsigError::other_with_cause("outer", NsigError::other("Function NF is not defined"));
        assert!(YmcFailureClassification::is_cache_clearing_failure(Some(
            &shallow
        )));
        assert!(!YmcFailureClassification::is_cache_clearing_failure(Some(
            &NsigError::other("some other error")
        )));
        assert!(!YmcFailureClassification::is_cache_clearing_failure(None));
    }

    #[test]
    fn webview_decipher_script_wrapper_matches_ymc_h() {
        let wrapped = WebViewDecipherScript::build("SCRIPT;", "NF", "a\"b");
        assert!(wrapped.starts_with("(function() {\nSCRIPT;\nvar params = [\"a\\\"b\"];\n"));
        assert!(wrapped.contains("if (typeof NF !== 'function')"));
        assert!(wrapped.contains("throw new Error('Function NF is not defined');"));
        assert!(wrapped.contains("var result = NF.apply(null, params);"));
        assert!(wrapped.contains("window.JsCallback.onSuccess(result.toString());"));
        assert!(wrapped.ends_with("})();"));
    }

    // ------------------------------------------------------------------
    // ne8 — preamble extraction + guard strip (exercised directly;
    // K82 covers it through the template pipeline test above)
    // ------------------------------------------------------------------

    #[test]
    fn ne8_extracts_split_preamble() {
        let js = "\"use strict\"; var AB = \"p,q\".split(\",\");var x=1;";
        let preamble = Ne8Preamble::extract(js).expect("preamble found");
        assert_eq!("var AB = \"p,q\".split(\",\")", preamble.code);
        assert_eq!("AB", preamble.name);
        assert_eq!("\"p,q\".split(\",\")", preamble.value);
    }

    #[test]
    fn ne8_extracts_array_preamble() {
        let js = "'use strict'; var AB = [\"a\", \"b\"];var x=1;";
        let preamble = Ne8Preamble::extract(js).expect("preamble found");
        assert_eq!("AB", preamble.name);
        assert_eq!("[\"a\", \"b\"]", preamble.value);
        assert_eq!("var AB = [\"a\", \"b\"]", preamble.code);
    }

    #[test]
    fn ne8_no_preamble_returns_none() {
        assert_eq!(None, Ne8Preamble::extract("var x=1;"));
    }

    #[test]
    fn ne8_assemble_prepends_preamble_and_strips_guard() {
        let js = "\"use strict\"; var AB = \"p,q\".split(\",\");";
        let assembled = "NF=function(a){x();; if (typeof q === \"undefined\") return a; return a}";
        let out = Ne8Preamble::assemble(&["a".to_string(), "{x();}".to_string()], assembled, js);
        assert_eq!(
            "var AB = \"p,q\".split(\",\"); NF=function(a){x();; return a}",
            out
        );
    }

    #[test]
    fn ne8_assemble_strips_guard_via_preamble_index_alternative() {
        let js = "\"use strict\"; var AB = \"p,q\".split(\",\");";
        let assembled = "NF=function(a){x();; if (typeof q === AB[12]) return a; return a}";
        let out = Ne8Preamble::assemble(&["a".to_string(), "{x();}".to_string()], assembled, js);
        assert_eq!(
            "var AB = \"p,q\".split(\",\"); NF=function(a){x();; return a}",
            out
        );
    }

    // ------------------------------------------------------------------
    // iz1 / dlp resolver
    // ------------------------------------------------------------------

    #[test]
    fn dlp_fallback_w8_pattern_resolves_name() {
        let js = ";NF=function(a){ var b=a; return \"x_w8_\"+b}";
        let resolved = DlpNFunctionNameResolver
            .resolve(js, "")
            .expect("resolve succeeds");
        assert_eq!(Some("NF".to_string()), resolved);
    }

    #[test]
    fn dlp_pattern_stage_resolves_array_index() {
        // PATTERN_D first alternative: `.get("n"))&&(b=` directly
        // followed by the nfunc — the `var` group stays empty, so
        // iz1.f breaks on this match and the name resolves through
        // the array. (An earlier fixture inserted `,c=a.get(b))&&(c=`
        // between `b=` and the nfunc; that text matches PATTERN_D
        // only via the `\b<var>=` alternative with var="c", which
        // sends iz1.f down the PATTERN_E branch and, with no `};`
        // after the match, into the substring failure + `_w8_`
        // fallback — exactly Kotlin's behaviour on that text.)
        let js = "var NFARR=[\"A0\",\"NFX\",\"A2\"];\n\
                  x.get(\"n\"))&&(b=NFARR[1](a)";
        let resolved = DlpNFunctionNameResolver
            .resolve(js, "")
            .expect("resolve succeeds");
        assert_eq!(Some("NFX".to_string()), resolved);
    }

    #[test]
    fn dlp_no_match_is_fallback_failure() {
        let e = DlpNFunctionNameResolver
            .resolve("var x=1;", "")
            .expect_err("resolve fails");
        assert_eq!("dlp fallback n function find fail", e.message);
    }

    // ------------------------------------------------------------------
    // eg1 structure — type names + order (K82)
    // ------------------------------------------------------------------

    struct FakeLeg {
        type_name: &'static str,
        result: Option<String>,
        failure: Option<NsigError>,
        order: Arc<Mutex<Vec<String>>>,
    }

    impl NsigSupplierLeg for FakeLeg {
        fn leg_type(&self) -> &str {
            self.type_name
        }

        fn deobfuscate<'a>(
            &'a self,
            _input: &'a DeobfuscationInput,
            _n_value: &'a str,
        ) -> NsigFuture<'a> {
            Box::pin(async move {
                self.order
                    .lock()
                    .expect("order poisoned")
                    .push(self.type_name.to_string());
                match &self.failure {
                    Some(failure) => Err(failure.clone()),
                    None => Ok(self.result.clone()),
                }
            })
        }
    }

    fn fake_leg(
        order: &Arc<Mutex<Vec<String>>>,
        type_name: &'static str,
        result: Option<&str>,
    ) -> Arc<dyn NsigSupplierLeg> {
        Arc::new(FakeLeg {
            type_name,
            result: result.map(str::to_string),
            failure: None,
            order: order.clone(),
        })
    }

    #[tokio::test]
    async fn eg1_leg_types_and_order_are_the_recovered_ones() {
        let order = Arc::new(Mutex::new(Vec::new()));
        let chain = Eg1NsigChain::new(vec![
            fake_leg(&order, "webview", Some("")),
            fake_leg(&order, "new_pipe", Some("")),
            fake_leg(&order, "dlp", Some("")),
            fake_leg(&order, "youtube_js", Some("WINNER")),
        ]);
        assert_eq!("combine", chain.leg_type());
        let input = DeobfuscationInput {
            player_code: "js".to_string(),
            known_signature: None,
        };
        assert_eq!(
            "WINNER",
            chain.run(&input, "n").await.expect("chain succeeds")
        );
        assert_eq!(
            vec!["webview", "new_pipe", "dlp", "youtube_js"],
            *order.lock().expect("order poisoned")
        );
        assert_eq!(
            Some("youtube_js".to_string()),
            chain.last_winning_leg_type()
        );
        assert_eq!(Some(3), chain.last_winning_leg_index());
    }

    #[tokio::test]
    async fn eg1_all_empty_throws_can_not_deobfuscate() {
        let order = Arc::new(Mutex::new(Vec::new()));
        let chain = Eg1NsigChain::new(vec![fake_leg(&order, "webview", None)]);
        let input = DeobfuscationInput {
            player_code: "js".to_string(),
            known_signature: None,
        };
        let e = chain.run(&input, "n").await.expect_err("chain fails");
        assert_eq!("can not deobfuscate param", e.message);
        assert!(e.is_player_js());
    }

    #[tokio::test]
    async fn eg1_first_failure_wins_and_generic_is_wrapped() {
        let order = Arc::new(Mutex::new(Vec::new()));
        let mut legs: Vec<Arc<dyn NsigSupplierLeg>> = Vec::new();
        for (type_name, failure) in [
            ("webview", NsigError::other("boom-generic")),
            ("new_pipe", NsigError::player("boom-player")),
        ] {
            legs.push(Arc::new(FakeLeg {
                type_name,
                result: None,
                failure: Some(failure),
                order: order.clone(),
            }));
        }
        let chain = Eg1NsigChain::new(legs);
        let input = DeobfuscationInput {
            player_code: "js".to_string(),
            known_signature: None,
        };
        let e = chain.run(&input, "n").await.expect_err("chain fails");
        // The FIRST failure is remembered; a generic one is wrapped
        // as "deobfuscated fail" with the original as cause.
        assert_eq!(
            NsigError::player_with_cause("deobfuscated fail", NsigError::other("boom-generic")),
            e
        );
    }

    #[tokio::test]
    async fn eg1_standard_chain_falls_through_unavailable_webview_to_vd7() {
        // Desktop honesty end-to-end: znc's bridge is absent, so the
        // chain must fall through to the vd7 template leg — never a
        // faked WebView result.
        let engine = Arc::new(RecordingEngine::new());
        let chain = Eg1NsigChain::standard(
            Arc::new(UnavailableWebViewDecipherBridge),
            resolver_returning(Some("NF")),
            zf5_with(engine),
            "SF",
        );
        let input = DeobfuscationInput {
            player_code: PLAIN_PLAYER_JS.to_string(),
            known_signature: None,
        };
        assert_eq!(
            "OUT",
            chain.run(&input, "n1").await.expect("chain succeeds")
        );
        assert_eq!(Some("new_pipe".to_string()), chain.last_winning_leg_type());
    }
}
