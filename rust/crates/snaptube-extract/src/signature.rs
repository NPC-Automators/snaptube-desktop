//! Sig / nsig deciphering, ported from the Kotlin
//! `SignatureDecipherer.kt` (EXTRACTOR-RE.md §2.4, Wave K2 Part A;
//! originals: `sites/youtube/b.java` — sig-function locator patterns and
//! script assembly, `sites/youtube/a.java` — JavaScriptPlayerManager,
//! `sites/youtube/JsFuncSignature.java`,
//! `sites/youtube/deobfuscation/FunctionExtractor.java`, `o.l9d` —
//! n-function name resolution, and `youtube/Parser.java`
//! `decipherLocal` / `resolveNParam`).
//!
//! R4 boundary (DecipherStages / NsigChain, per the Extractor Port
//! Program addendum in `rust/CONTRACT.md`): the K8.2 stage files
//! are ported in `decipher_stages` / `nsig_chain` and wired in
//! here. Concretely, in this file:
//!  - [`PlayerScriptAssembler::extract_function_source`] uses the
//!    verbatim `yf5`/`xr5` port in `decipher_stages` (R4) — needle
//!    search with its preceding-character skip rule and the `i > 1`
//!    quirk, remainder cut by the real tokenizer.
//!  - The `o.ne8` preamble prepend in `b.f` script assembly and the
//!    `ne8.d` guard strip on the n-side are not applied (R4).
//!  - The `o.zf5` facade (`Zf5Stage` in Kotlin) is not ported: its
//!    two steps map directly onto the [`JsEngine`] trait here —
//!    `zf5.a` is `JsEngine::compile`, `zf5.b` is
//!    `JsEngine::call_function` — with the same failure messages at the
//!    call sites the Kotlin manager raises from `Zf5Stage` failures.
//!  - [`PlayerJsManager::decipher_n_param`] runs the recovered
//!    `o.eg1` supplier chain (znc "webview" → vd7 "new_pipe" → iz1
//!    "dlp" → t2d "youtube_js") from `nsig_chain` (R4), built once
//!    per player state exactly as Kotlin's `runNsigChain` builds it;
//!    the znc leg runs through the WebView bridge seam, which
//!    defaults to the honest unavailable bridge on desktop.
//!
//! Two transcription notes:
//!  - The Kotlin/Java regexes for locator patterns 2, 3 and 7 use
//!    backreferences (`\1`, `\2`), which the Rust `regex` crate does
//!    not support. Those three are transcribed as looser patterns whose
//!    extra capture groups are then required to be EQUAL to the group
//!    the backreference pinned — matching behaviour is the same, and
//!    the first equality-satisfying match wins, as with the source's
//!    `find()`.
//!  - The Kotlin manager hashes player URLs with SHA-256
//!    (`MessageDigest`); this crate has no `sha2` dependency, so a
//!    small in-file SHA-256 ([`sha256_hex`]) serves that one call site.

use std::collections::HashMap;
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;

use crate::decipher_stages::Zf5Stage;
use crate::error::{codes, ExtractError, ExtractResult, ExtractionException};
use crate::js_engine::{JsEngine, JsEngineException};
use crate::nsig_chain::{
    DeobfuscationInput, Eg1NsigChain, UnavailableWebViewDecipherBridge, WebViewDecipherBridge,
};
use crate::model::{ExtractedMediaInfo, FormatOption, MediaKind};
use crate::transport::HttpTransport;

/// Desktop counterpart of the original's `ParsingException` for
/// player-JS failures. The Kotlin class also carries an optional
/// `cause`; Rust error chaining is left to callers, so there is no
/// cause field here.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerJsException {
    pub message: String,
}

impl PlayerJsException {
    pub fn new(message: impl Into<String>) -> Self {
        PlayerJsException {
            message: message.into(),
        }
    }
}

impl fmt::Display for PlayerJsException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for PlayerJsException {}

// ---------------------------------------------------------------------------
// JsFuncSignature (JsFuncSignature.java)
// ---------------------------------------------------------------------------

/// One decipher-function argument, mirroring
/// `JsFuncSignature.ArgumentType`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SigArg {
    /// A literal constant rendered verbatim into the call (source:
    /// CONSTANT).
    Constant(String),
    /// The runtime input, mapped positionally to a/b/c (source: INPUT).
    Input,
    /// The modern 3-arg URL-helper form; standalone execution is
    /// refused (source: URL_HELPER).
    UrlHelper,
}

/// Mirror of `JsFuncSignature.java`: function name + ordered argument
/// descriptors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JsFuncSignature {
    pub func_name: String,
    pub args: Vec<SigArg>,
}

// ---------------------------------------------------------------------------
// SHA-256 (for PlayerJsManager::player_id_for; see the module doc)
// ---------------------------------------------------------------------------

/// Lowercase hex SHA-256 of `data`, matching the Kotlin manager's
/// `MessageDigest.getInstance("SHA-256")` + `%02x` formatting.
fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, word) in w.iter_mut().take(16).enumerate() {
            *word = u32::from_be_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = String::with_capacity(64);
    for value in h {
        out.push_str(&format!("{value:08x}"));
    }
    out
}

// ---------------------------------------------------------------------------
// Sig function location (b.g + the g49 pattern table in b.java)
// ---------------------------------------------------------------------------

/// The locator's compiled pattern table (Kotlin: the `PATTERN_*`
/// fields of `SigFunctionLocator`).
struct LocatorPatterns {
    url_helper: Regex,
    constant_input: Regex,
    decode_variant: Regex,
    h_s: Regex,
    c: Regex,
    classic_split: Regex,
    split_param: Regex,
}

fn locator_patterns() -> &'static LocatorPatterns {
    static PATTERNS: OnceLock<LocatorPatterns> = OnceLock::new();
    PATTERNS.get_or_init(|| LocatorPatterns {
        // Pattern 1 — URL_HELPER form. b.l compiles it with flags 32
        // (DOTALL, the `(?s)` prefix here).
        url_helper: Regex::new(
            r#"(?s)([a-zA-Z0-9_$]{2,})=function\s*\([a-zA-Z0-9_$]+,[a-zA-Z0-9_$]+,[a-zA-Z0-9_$]+\)\{(?:[^}{]{0,600}\bnew\s+g\.[a-zA-Z0-9_$]+\s*\([a-zA-Z0-9_$]+,(?:!0|true)\)[^}{]{0,400}\.set\(["']alr["'],["']yes["']\)[^}{]{0,200}\breturn\b)"#,
        )
        .expect("static sig pattern 1"),
        // Pattern 2 — b.m: func = group 2, args = [CONSTANT(group 3),
        // INPUT]; group count must be 3. The source's `\1`
        // backreferences become groups 2 and 5 here, required equal to
        // group 1 (see the module doc): groups are (var, var, name,
        // constant, var).
        constant_input: Regex::new(
            r"\b([a-zA-Z0-9_$]+)&&\(([a-zA-Z0-9_$]+)=([a-zA-Z0-9_$]{2,})\((?:(\d+),decodeURIComponent)\)\(([a-zA-Z0-9_$]+)\)\)",
        )
        .expect("static sig pattern 2"),
        // Pattern 3 — g49 int form, group 3 is the function name. The
        // source's `\1` backreferences become groups 2 and 4 here,
        // required equal to group 1: groups are (var, var, name, var).
        decode_variant: Regex::new(
            r"\b([a-zA-Z0-9_$]+)&&\(([a-zA-Z0-9_$]+)=([a-zA-Z0-9_$]{2,})\(decodeURIComponent\(([a-zA-Z0-9_$]+)\)\)",
        )
        .expect("static sig pattern 3"),
        // Pattern 4 — g49 int form, group 1.
        h_s: Regex::new(r"\bm=([a-zA-Z0-9$]{2,})\(decodeURIComponent\(h\.s\)\)")
            .expect("static sig pattern 4"),
        // Pattern 5 — g49 int form, group 1. NOT a verbatim duplicate
        // of pattern 3: it is pattern 3's c-specialisation, with
        // different strings (the variable is pinned to the literal
        // `c`, and the source pattern has no closing paren). Pattern 3
        // matches a superset of pattern 5's shape and is tried first,
        // so pattern 5 is unreachable (shadowed) through locate() — it
        // is kept for table fidelity.
        c: Regex::new(r"\bc&&\(c=([a-zA-Z0-9$]{2,})\(decodeURIComponent\(c\)\)")
            .expect("static sig pattern 5"),
        // Pattern 6 — classic split-based decipher, group 1.
        classic_split: Regex::new(
            r#"(?:\b|[^a-zA-Z0-9$])([a-zA-Z0-9$]{2,})\s*=\s*function\(\s*a\s*\)\s*\{\s*a\s*=\s*a\.split\(\s*""\s*\)"#,
        )
        .expect("static sig pattern 6"),
        // Pattern 7 — split-based variant capturing the parameter
        // name, group 1. The source's `\2` backreferences become
        // groups 3 and 4 here, required equal to group 2.
        split_param: Regex::new(
            r#"([\w$]+)\s*=\s*function\((\w+)\)\{\s*(\w+)=\s*(\w+)\.split\(""\)\s*;"#,
        )
        .expect("static sig pattern 7"),
    })
}

/// Sig-function location (Kotlin object `SigFunctionLocator`).
pub struct SigFunctionLocator;

impl SigFunctionLocator {
    /// b.k: a signature is URL_HELPER-typed iff its first arg is
    /// URL_HELPER.
    pub fn is_url_helper(sig: &JsFuncSignature) -> bool {
        matches!(sig.args.first(), Some(SigArg::UrlHelper))
    }

    /// b.g: try the patterns in table order; the first match wins. The
    /// `g49` int-constructor entries — "group N is the function name,
    /// single INPUT argument" — were confirmed verbatim by the
    /// recovered `o.g49` (doc 04 §3.4).
    ///
    /// Errors with the source's exact failure message when no pattern
    /// matches.
    pub fn locate(js: &str) -> Result<JsFuncSignature, PlayerJsException> {
        let patterns = locator_patterns();
        // 1. URL_HELPER (b.l).
        if let Some(m) = patterns.url_helper.captures(js) {
            let name = m[1].to_string();
            if !name.is_empty() {
                return Ok(JsFuncSignature {
                    func_name: name,
                    args: vec![SigArg::UrlHelper],
                });
            }
        }
        // 2. CONSTANT + INPUT (b.m). First backreference-satisfying
        // match wins; an empty name falls through to the next pattern,
        // exactly as the source's find-then-check shape.
        for m in patterns.constant_input.captures_iter(js) {
            if m[1] == m[2] && m[1] == m[5] {
                let name = m[3].to_string();
                if !name.is_empty() {
                    return Ok(JsFuncSignature {
                        func_name: name,
                        args: vec![SigArg::Constant(m[4].to_string()), SigArg::Input],
                    });
                }
                break;
            }
        }
        // 3–7. g49 int form: named group is the function, single INPUT
        // arg.
        for m in patterns.decode_variant.captures_iter(js) {
            if m[1] == m[2] && m[1] == m[4] {
                let name = m[3].to_string();
                if !name.is_empty() {
                    return Ok(JsFuncSignature {
                        func_name: name,
                        args: vec![SigArg::Input],
                    });
                }
                break;
            }
        }
        if let Some(m) = patterns.h_s.captures(js) {
            let name = m[1].to_string();
            if !name.is_empty() {
                return Ok(JsFuncSignature {
                    func_name: name,
                    args: vec![SigArg::Input],
                });
            }
        }
        if let Some(m) = patterns.c.captures(js) {
            let name = m[1].to_string();
            if !name.is_empty() {
                return Ok(JsFuncSignature {
                    func_name: name,
                    args: vec![SigArg::Input],
                });
            }
        }
        if let Some(m) = patterns.classic_split.captures(js) {
            let name = m[1].to_string();
            if !name.is_empty() {
                return Ok(JsFuncSignature {
                    func_name: name,
                    args: vec![SigArg::Input],
                });
            }
        }
        for m in patterns.split_param.captures_iter(js) {
            if m[2] == m[3] && m[2] == m[4] {
                let name = m[1].to_string();
                if !name.is_empty() {
                    return Ok(JsFuncSignature {
                        func_name: name,
                        args: vec![SigArg::Input],
                    });
                }
                break;
            }
        }
        Err(PlayerJsException::new(
            "Could not find deobfuscation function with any of the known patterns",
        ))
    }
}

// ---------------------------------------------------------------------------
// Script assembly (b.c / b.d / b.e / b.f / b.h)
// ---------------------------------------------------------------------------

/// Internal failure shape for script assembly: `Player` failures are
/// rethrown as-is by `b.f`'s catch, every other failure is wrapped as
/// "Could not parse deobfuscation function" (Kotlin: the generic
/// `catch (e: Exception)` around the `PlayerJsException` catch).
enum BuildError {
    Player(PlayerJsException),
    Other(String),
}

type BuildResult<T> = Result<T, BuildError>;

impl From<PlayerJsException> for BuildError {
    fn from(e: PlayerJsException) -> Self {
        BuildError::Player(e)
    }
}

/// Transform-object name lookup inside the function source, verbatim
/// from b.f.
fn transform_obj_name_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r";([A-Za-z0-9_$]{2,})(?:\.\.\.\(|\[)").expect("static transform-obj regex")
    })
}

/// Script assembly (Kotlin object `PlayerScriptAssembler`).
/// The caller-supplied `zf5.a` compile check taken by
/// [`PlayerScriptAssembler::build_deobfuscation_script`] (the manager
/// passes the engine's compile; `None` = no validation).
type ValidateFunctionSource<'a> = &'a (dyn Fn(&str) -> Result<(), JsEngineException> + 'a);

pub struct PlayerScriptAssembler;

impl PlayerScriptAssembler {
    /// Positional input names, verbatim from b.a = {"a", "b", "c"}.
    const INPUT_NAMES: [&'static str; 3] = ["a", "b", "c"];

    /// b.c: render the argument list for the deobfuscate wrapper.
    /// A signature with at most one arg renders as just `a`. Otherwise
    /// CONSTANT args render verbatim, INPUT args map positionally to
    /// a/b/c, and a fourth INPUT throws with the source's exact
    /// message. URL_HELPER args are skipped by the source's c()/d()
    /// checks (such signatures never reach the standalone builder —
    /// b.f refuses them first); the separator quirk is preserved: the
    /// `,` is appended before the arg dispatch, so a skipped URL_HELPER
    /// arg after content still leaves its comma.
    ///
    /// The Kotlin throw is an `IllegalArgumentException`; here it
    /// surfaces as a [`PlayerJsException`] carrying the same message.
    pub fn render_args(sig: &JsFuncSignature) -> Result<String, PlayerJsException> {
        Self::render_args_inner(sig).map_err(|e| match e {
            BuildError::Player(p) => p,
            BuildError::Other(message) => PlayerJsException::new(message),
        })
    }

    fn render_args_inner(sig: &JsFuncSignature) -> BuildResult<String> {
        if sig.args.len() <= 1 {
            return Ok(Self::INPUT_NAMES[0].to_string());
        }
        let mut sb = String::new();
        let mut input_index = 0usize;
        for arg in &sig.args {
            if !sb.is_empty() {
                sb.push(',');
            }
            match arg {
                SigArg::Constant(value) => sb.push_str(value),
                SigArg::Input => {
                    if input_index > 2 {
                        return Err(BuildError::Other(
                            "input argument count is more than 3".to_string(),
                        ));
                    }
                    sb.push_str(Self::INPUT_NAMES[input_index]);
                    input_index += 1;
                }
                // Skipped, mirroring b.c's continue.
                SigArg::UrlHelper => {}
            }
        }
        Ok(sb)
    }

    /// Brace-balance truncation — a port of `FunctionExtractor.b`:
    /// copy characters, counting `{`/`}`, and stop as soon as the
    /// balance returns to 0. (Not `yf5`: since Wave K8.2 the
    /// function-remainder extraction is the verbatim `Yf5` port in
    /// DecipherStages.kt, whose brace balance runs on the
    /// Xr5Tokenizer — R4 here, see the module doc.)
    pub fn truncate_at_brace_balance(text: &str) -> String {
        let mut sb = String::new();
        let mut balance: i32 = 0;
        for c in text.chars() {
            if c == '{' {
                balance += 1;
            }
            if c == '}' {
                balance -= 1;
            }
            sb.push(c);
            if balance == 0 {
                break;
            }
        }
        sb
    }

    /// b.d: `funcName + "=function"` + the brace-matched remainder.
    /// Since Wave K8.2 the Kotlin body is the VERBATIM `o.yf5.a` port
    /// (`Yf5` in DecipherStages.kt); since R4 this body IS that port:
    /// [`crate::decipher_stages::Yf5::extract`] performs the needle
    /// search (occurrences preceded by a letter/digit/`_`/`&`/`.` are
    /// skipped, with the source's `i > 1` loop-condition quirk
    /// preserved) and returns the tokenizer-cut remainder. Error
    /// messages are yf5's exact ones ("Start not found" / "Could not
    /// find matching braces").
    pub fn extract_function_source(js: &str, func_name: &str) -> Result<String, PlayerJsException> {
        let prefix = format!("{func_name}=function");
        let remainder = crate::decipher_stages::Yf5::extract(js, &prefix)?;
        Ok(format!("{prefix}{remainder}"))
    }

    /// b.e (fallback when b.d fails): regex-extract the function and
    /// prefix it with `var `, verbatim pattern from the source.
    pub fn extract_function_source_fallback(
        js: &str,
        func_name: &str,
    ) -> Result<String, PlayerJsException> {
        let pattern_text = format!(
            r"[^\w$.]({}=function\([a-zA-Z0-9_,]+\)\{{.+?\}})",
            regex::escape(func_name)
        );
        let pattern = Regex::new(&pattern_text).expect("fallback pattern is valid");
        let m = pattern.captures(js).ok_or_else(|| {
            PlayerJsException::new(format!("Failed to find pattern \"{pattern_text}\""))
        })?;
        Ok(format!("var {}", &m[1]))
    }

    /// b.h: extract the transform-object definition for `obj_name`.
    ///
    /// SUBSTITUTION (documented in the Kotlin source): the source uses
    /// the regex `(var <obj>=\{(?>.|\n)+?\}\};)` — Kotlin/Java Regex
    /// has no atomic groups `(?>...)`, so the extraction is done
    /// manually: locate `var <obj>={` and brace-balance-scan to the
    /// matching close, requiring the `;` the source pattern demands,
    /// then strip newlines exactly like b.h does.
    pub fn extract_transform_object(js: &str, obj_name: &str) -> Result<String, PlayerJsException> {
        let marker = format!("var {obj_name}={{");
        let not_found = || PlayerJsException::new(format!("Failed to find pattern \"{marker}\""));
        let start = js.find(&marker).ok_or_else(not_found)?;
        let brace_start = start + marker.len() - 1;
        let balanced = Self::truncate_at_brace_balance(&js[brace_start..]);
        if !balanced.ends_with('}') {
            return Err(not_found());
        }
        let end = brace_start + balanced.len();
        if end >= js.len() || js.as_bytes()[end] != b';' {
            return Err(not_found());
        }
        Ok(js[start..end + 1].replace('\n', ""))
    }

    /// b.f: build the standalone deobfuscation script —
    /// [transform object] + [function source] +
    /// `function deobfuscate(a){...}`.
    ///
    /// K7-A1 / K8.2 notes from the Kotlin source: the `o.ne8` preamble
    /// statement is prepended when one is present — DEFERRED to R4
    /// here (see the module doc); the guard-clause strip is
    /// `ne8.d`-only and applies to the n-side assembly, not here. The
    /// source's `zf5.a(functionSource)` compile step sits exactly
    /// here — after the b.d/b.e extraction, before assembly — and is
    /// supplied by the caller as `validate_function_source` (the
    /// manager passes the engine's compile); a validation failure is
    /// wrapped by the generic catch below as "Could not parse
    /// deobfuscation function", exactly as `b.f` wraps `zf5.a`
    /// failures. `None` = no validation (direct callers/tests).
    pub fn build_deobfuscation_script(
        js: &str,
        validate_function_source: Option<ValidateFunctionSource<'_>>,
    ) -> Result<String, PlayerJsException> {
        match Self::build_inner(js, validate_function_source) {
            Ok(script) => Ok(script),
            Err(BuildError::Player(e)) => Err(e),
            Err(BuildError::Other(_)) => Err(PlayerJsException::new(
                "Could not parse deobfuscation function",
            )),
        }
    }

    fn build_inner(
        js: &str,
        validate_function_source: Option<ValidateFunctionSource<'_>>,
    ) -> BuildResult<String> {
        let sig = SigFunctionLocator::locate(js)?;
        if SigFunctionLocator::is_url_helper(&sig) {
            return Err(PlayerJsException::new(
                "URL helper sig format requires WebView execution, not standalone JS",
            )
            .into());
        }
        let function_source = match Self::extract_function_source(js, &sig.func_name) {
            Ok(source) => source,
            Err(_) => Self::extract_function_source_fallback(js, &sig.func_name)?,
        };
        if let Some(validate) = validate_function_source {
            validate(&function_source).map_err(|e| BuildError::Other(e.message))?;
        }
        let obj_name = transform_obj_name_pattern()
            .captures(&function_source)
            .map(|m| m[1].to_string())
            .ok_or_else(|| {
                BuildError::Player(PlayerJsException::new(format!(
                    "Failed to find pattern \"{}\"",
                    transform_obj_name_pattern().as_str()
                )))
            })?;
        let transform = Self::extract_transform_object(js, &obj_name)?;
        let assembled = format!(
            "{transform}{function_source};function deobfuscate(a){{return {}({});}}",
            sig.func_name,
            Self::render_args_inner(&sig)?
        );
        // K7-A1: the ne8 preamble prepend lands with R4's Ne8Preamble.
        Ok(assembled)
    }
}

// ---------------------------------------------------------------------------
// n-function extraction (deobfuscation/FunctionExtractor.java)
// ---------------------------------------------------------------------------

/// Mirror of `FunctionExtractor.FunctionNotFoundException`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionNotFoundException {
    pub message: String,
}

impl FunctionNotFoundException {
    pub fn new(message: impl Into<String>) -> Self {
        FunctionNotFoundException {
            message: message.into(),
        }
    }
}

impl fmt::Display for FunctionNotFoundException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for FunctionNotFoundException {}

/// n-function extraction (Kotlin object `NFunctionExtractor`).
pub struct NFunctionExtractor;

impl NFunctionExtractor {
    /// FunctionExtractor.a: returns (params, body) for the named
    /// function. The regex is the source's, compiled with flags 32
    /// (DOTALL, the `(?s)` prefix here) and the name quoted; the
    /// captured body is then brace-balance truncated by
    /// FunctionExtractor.b (see
    /// [`PlayerScriptAssembler::truncate_at_brace_balance`]).
    ///
    /// Faithful quirk: the body group is lazy (`\{.*?\}`), so it ends
    /// at the first `}`; for a body whose first closing brace is an
    /// inner one, the extracted body is truncated there — exactly as
    /// the source behaves.
    pub fn extract_function_parts(
        js: &str,
        name: &str,
    ) -> Result<(String, String), FunctionNotFoundException> {
        let escaped = regex::escape(name);
        let pattern = Regex::new(&format!(
            r"(?s)(?:\s*{escaped}\s*=\s*function\s*|(?:var|const|let)\s*{escaped}\s*=\s*function|(?:function\s*=\s*{escaped}\s*))\s*\(([^\)]*)\)\s*(\{{.*?\}})"
        ))
        .expect("n-function pattern is valid");
        let m = pattern.captures(js).ok_or_else(|| {
            FunctionNotFoundException::new(format!("Could not find JS function \"{name}\""))
        })?;
        let raw_params = m[1].trim();
        let params = if raw_params.is_empty() {
            String::new()
        } else {
            let split = Regex::new(r"\s*,\s*").expect("static param split regex");
            split.split(raw_params).collect::<Vec<_>>().join(",")
        };
        let body = PlayerScriptAssembler::truncate_at_brace_balance(m[2].trim());
        Ok((params, body))
    }

    /// The extracted function as a runnable definition,
    /// `name=function(params){body}`. (K8.2: the chain's template
    /// legs run the recovered `a.a()` pipeline — `L9dSourceExtraction`
    /// candidate + `TemplateScriptAssembly`, R4; this bare definition
    /// remains for direct callers.)
    pub fn extract_function(js: &str, name: &str) -> Result<String, FunctionNotFoundException> {
        let (params, body) = Self::extract_function_parts(js, name)?;
        Ok(format!("{name}=function({params}){body}"))
    }
}

// ---------------------------------------------------------------------------
// n-function name resolution (o.l9d — recovered, Wave K5-A)
// ---------------------------------------------------------------------------

/// Resolves the throttling (n) function name from base.js + the sig
/// function name (Kotlin `fun interface NFunctionNameResolver`).
/// Implementations signal failure by throwing in Kotlin; here they
/// return it as the `Err` variant. A Kotlin `null` return is
/// `Ok(None)`.
pub trait NFunctionNameResolver: Send + Sync {
    fn resolve(&self, js: &str, sig_func_name: &str) -> Result<Option<String>, PlayerJsException>;
}

/// Infallible closures are resolvers too (the Kotlin tests inject
/// SAM lambdas such as `{ _, _ -> "NF" }`).
impl<F> NFunctionNameResolver for F
where
    F: Fn(&str, &str) -> Option<String> + Send + Sync,
{
    fn resolve(&self, js: &str, sig_func_name: &str) -> Result<Option<String>, PlayerJsException> {
        Ok(self(js, sig_func_name))
    }
}

/// The `l9d.d` n-function name patterns, in table order, verbatim.
fn l9d_name_patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r"null\)(?:&&)?\(?[a-zA-Z]=([_a-zA-Z0-9$]+)\[(\d+)]\([a-zA-Z0-9]\)")
                .expect("static l9d pattern 1"),
            Regex::new(r#"(?x)&&\(b="n+"\[[a-zA-Z0-9.+$]+\],c=a\.get\(b\)\)&&\(c=([a-zA-Z0-9$]+)(?:\[(\d+)\])?\([a-zA-Z0-9]\)"#)
                .expect("static l9d pattern 2"),
            Regex::new(r"[a-zA-Z0-9$_]+\([a-zA-Z0-9$_]+\),[a-zA-Z0-9$_]+=[a-zA-Z0-9$_]+\.[a-zA-Z0-9$_]+\[[a-zA-Z0-9$_]+]\|\|null\)&&\([a-zA-Z0-9$_]+=([a-zA-Z0-9$_]+)\[(\d+)]\(")
                .expect("static l9d pattern 3"),
            Regex::new(r#"[a-zA-Z0-9$_]="nn"\[\+[a-zA-Z0-9$_]+\.[a-zA-Z0-9$_]+],[a-zA-Z0-9$_]+\([a-zA-Z0-9$_]+\),[a-zA-Z0-9$_]+=[a-zA-Z0-9$_]+\.[a-zA-Z0-9$_]+\[[a-zA-Z0-9$_]+]\|\|null\)&&\([a-zA-Z0-9$_]+=([a-zA-Z0-9$_]+)\[(\d+)]"#)
                .expect("static l9d pattern 4"),
            Regex::new(r#"[a-zA-Z0-9$_]="nn"\[\+[a-zA-Z0-9$_]+\.[a-zA-Z0-9$_]+],[a-zA-Z0-9$_]+=[a-zA-Z0-9$_]+\.get\([a-zA-Z0-9$_]+\)\).+\|\|([a-zA-Z0-9$_]+)\(""\)"#)
                .expect("static l9d pattern 5"),
            Regex::new(r#"[a-zA-Z0-9$_]="nn"\[\+[a-zA-Z0-9$_]+\.[a-zA-Z0-9$_]+],[a-zA-Z0-9$_]+=[a-zA-Z0-9$_]+\.get\([a-zA-Z0-9$_]+\)\)&&\([a-zA-Z0-9$_]+=([a-zA-Z0-9$_]+)\[(\d+)]"#)
                .expect("static l9d pattern 6"),
            Regex::new(r"\([a-zA-Z0-9$_]=String\.fromCharCode\(110\),[a-zA-Z0-9$_]=[a-zA-Z0-9$_]\.get\([a-zA-Z0-9$_]\)\)&&\([a-zA-Z0-9$_]=([a-zA-Z0-9$_]+)(?:\[(\d+)])?\([a-zA-Z0-9$_]\)")
                .expect("static l9d pattern 7"),
            Regex::new(r#"\.get\("n"\)\)&&\([a-zA-Z0-9$_]=([a-zA-Z0-9$_]+)(?:\[(\d+)])?\([a-zA-Z0-9$_]\)"#)
                .expect("static l9d pattern 8"),
        ]
    })
}

/// Faithful port of the recovered `o.l9d` n-function NAME resolution
/// (`l9d.b`, gated by `l9d.d`), from the audit artifacts of run
/// 46904763920 (`jadx-extractor-sources/filtered/classes4/o/l9d.java`,
/// read verbatim — the pattern strings in [`l9d_name_patterns`] are
/// transcribed character-for-character from that file, Java string
/// escapes decoded).
///
/// Semantics, mirroring `l9d.b`:
///  1. Legacy-marker gate (`l9d.d` over the `l9d.c` marker list): if
///     none of the markers occurs in the player code, resolution is
///     skipped with the source's exact failure, `"skip legacy n
///     function patterns: legacy markers absent in player code"`.
///  2. The 8 patterns of `l9d.d` are tried in table order via the
///     `RegexParser.e` rule (first pattern whose `find()` succeeds
///     wins). Group 1 is the candidate name; when the winning pattern
///     has exactly one group it is returned directly.
///  3. Otherwise group 2 is an index into a name array: the source
///     resolves `var <group1>\s*=\s*\[(.+?)][;,]`, splits the captured
///     list on `,` and returns element `group2` (verbatim regex from
///     `l9d.b`; note the source's own character class `[;,]` after
///     the closing bracket).
///  4. Any failure in steps 2–3 is wrapped in the source's exact
///     message, `"Could not find deobfuscation function with any of
///     the known patterns in the base JavaScript player code"`.
///
/// The `sig_func_name` parameter of the seam is unused: `l9d.b` takes
/// only the player code. `l9d`'s other entry points: `l9d.c` (n-value
/// extraction from a URL) is covered by [`PlayerJsDecipherer`]'s
/// raw-query-param handling; `l9d.d` is the marker gate above (also
/// reused by the dlp leg, R4); `l9d.a` (function-source extraction)
/// is ported as its own stage since Wave K8.2 (`L9dSourceExtraction`,
/// R4).
///
/// K7-A1 settled role: this resolver is the name-resolution half of
/// the chain's `vd7` ("new_pipe") leg — NOT the live supplier by
/// itself. The live supplier is the `o.eg1` composite (R4).
pub struct PatternNFunctionNameResolver;

impl PatternNFunctionNameResolver {
    /// l9d.c: the legacy markers, verbatim.
    const LEGACY_MARKERS: [&'static str; 4] = [
        "\"nn\"[",
        "=\"n\"[",
        "String.fromCharCode(110)",
        ".get(\"n\"))&&(",
    ];

    const WRAPPED_FAILURE: &'static str = "Could not find deobfuscation function with any of the known patterns in the base JavaScript player code";

    /// l9d.d: true iff any legacy marker occurs in `js`.
    pub fn has_legacy_marker(js: &str) -> bool {
        !js.is_empty() && Self::LEGACY_MARKERS.iter().any(|m| js.contains(m))
    }

    fn resolve_inner(js: &str) -> Result<String, PlayerJsException> {
        // Step 2 — RegexParser.e over l9d.d: first matching pattern
        // wins.
        let mut found = None;
        for pattern in l9d_name_patterns() {
            if let Some(m) = pattern.captures(js) {
                found = Some(m);
                break;
            }
        }
        let m = found.ok_or_else(|| PlayerJsException::new("no l9d pattern matched"))?;
        let candidate = m[1].to_string();
        // Capture count includes group 0, as in Kotlin's groupValues:
        // size 2 ⟺ the pattern has exactly one group.
        if m.len() == 2 {
            return Ok(candidate);
        }
        // Step 3 — group 2 indexes the `var <candidate> = [...]` name
        // array.
        let index: usize = m
            .get(2)
            .and_then(|g| g.as_str().parse().ok())
            .ok_or_else(|| PlayerJsException::new("l9d pattern matched without an array index"))?;
        let array_pattern_text = format!(r"var {}\s*=\s*\[(.+?)][;,]", regex::escape(&candidate));
        let array_pattern = Regex::new(&array_pattern_text).expect("l9d array pattern is valid");
        let array_match = array_pattern.captures(js).ok_or_else(|| {
            PlayerJsException::new(format!("Failed to find pattern \"{array_pattern_text}\""))
        })?;
        array_match[1]
            .split(',')
            .nth(index)
            .map(str::to_string)
            .ok_or_else(|| PlayerJsException::new("l9d array index out of bounds"))
    }
}

impl NFunctionNameResolver for PatternNFunctionNameResolver {
    fn resolve(&self, js: &str, _sig_func_name: &str) -> Result<Option<String>, PlayerJsException> {
        // Step 1 — l9d.d legacy-marker gate (l9d.b's entry check).
        if !Self::has_legacy_marker(js) {
            return Err(PlayerJsException::new(
                "skip legacy n function patterns: legacy markers absent in player code",
            ));
        }
        // Step 4 — l9d.b's wrap of any pattern-stage failure.
        Self::resolve_inner(js)
            .map(Some)
            .map_err(|_| PlayerJsException::new(Self::WRAPPED_FAILURE))
    }
}

// ---------------------------------------------------------------------------
// Player JS manager (sites/youtube/a.java — JavaScriptPlayerManager)
// ---------------------------------------------------------------------------

/// The boxed future returned by a [`WatchPageFetcher`].
pub type WatchPageFuture = Pin<Box<dyn Future<Output = String> + Send>>;

/// Watch-page fetcher seam (Kotlin: the manager's
/// `watchPageFetcher: suspend (videoId: String) -> String` constructor
/// parameter). Failures are expressed by returning an empty page,
/// which discovery treats as "no player URL", mirroring the Kotlin
/// `runCatching { … }.getOrNull()` around the fetcher call.
pub type WatchPageFetcher = Arc<dyn Fn(String) -> WatchPageFuture + Send + Sync>;

/// Per-player mutable state (Kotlin: `PlayerJsManager.PlayerState`).
/// The Kotlin class guards the fetch with a coroutine `Mutex` and
/// reads the remaining fields lock-free (`@Volatile`); here every
/// field sits behind one tokio mutex, held across the fetch await
/// exactly as the source's `withLock` block does.
struct PlayerStateInner {
    js: Option<String>,
    sig_script: Option<String>,
    sig_func_name: Option<String>,
    sig_build_failure: Option<PlayerJsException>,
    sts: Option<i64>,
    failure_count: u32,
    last_failure_at_ms: i64,
    cached_failure: Option<PlayerJsException>,
    cached_failure_at_ms: i64,
    n_cache: HashMap<String, String>,
    n_script: Option<String>,
    n_func_name: Option<String>,
    n_build_failure: Option<PlayerJsException>,
    n_succeeded: bool,
    /// The full located sig signature (the `ci2` knownSignature).
    sig_signature: Option<JsFuncSignature>,
    /// The per-player `o.eg1` chain, built once (Kotlin
    /// `state.nsigChain`).
    nsig_chain: Option<Arc<Eg1NsigChain>>,
}

impl PlayerStateInner {
    fn new() -> Self {
        PlayerStateInner {
            js: None,
            sig_script: None,
            sig_func_name: None,
            sig_build_failure: None,
            sts: None,
            failure_count: 0,
            last_failure_at_ms: 0,
            cached_failure: None,
            cached_failure_at_ms: 0,
            n_cache: HashMap::new(),
            n_script: None,
            n_func_name: None,
            n_build_failure: None,
            n_succeeded: false,
            sig_signature: None,
            nsig_chain: None,
        }
    }
}

struct PlayerState {
    inner: tokio::sync::Mutex<PlayerStateInner>,
}

/// Parser.PLAYER_JS_PATTERNS, verbatim.
fn player_js_patterns() -> &'static [Regex] {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r#""jsUrl":"(.*?base\.js)""#).expect("static player-js pattern 1"),
            Regex::new(r#""js":"(.*?base\.js)""#).expect("static player-js pattern 2"),
            Regex::new(r#""PLAYER_JS_URL":"(.*?base\.js)""#).expect("static player-js pattern 3"),
            Regex::new(r#"src\s*=\s*"(.*?base\.js)""#).expect("static player-js pattern 4"),
        ]
    })
}

/// b.i's STS pattern.
fn sts_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"signatureTimestamp[=:](\d+)").expect("static STS regex"))
}

/// Parser's page-level STS fallback pattern.
fn sts_fallback_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r#""STS"\s*:\s*(\d+)"#).expect("static STS fallback regex"))
}

fn player_id_segment_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r"/player/([^/]+)/").expect("static player-id regex"))
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn is_blank(s: &str) -> bool {
    s.trim().is_empty()
}

/// Per-player base.js cache + decipher execution, porting `a.java`.
///
/// Instances in the original are keyed by a player-id hash
/// (`o.c8d.g`); here a single manager holds per-player state keyed
/// the same way: the URL's `/player/<id>/` segment when present, else
/// the SHA-256 of the URL, else the default/global literal id
/// `"9f4cc5e4"` for the no-URL case.
///
/// Failure decay (a.java): a fetch is guarded by a lock with a 15 s
/// timeout; after >= 5 failures extraction is blocked for 5 minutes;
/// a cached failure (ParsingException in the original) is rethrown
/// until 30 minutes have passed, then state resets. Once STS + sig +
/// a successful n deobfuscation are all obtained, the base.js source
/// is dropped to save memory (a.z).
///
/// The original tries a WebView bridge first for signatures and falls
/// back to the standalone engine; the sig path here remains the
/// standalone one (the original's own fallback — its WebView sig leg
/// is `a.c()`/`oe8.c`, a separate call site from the nsig chain's
/// `znc`). Player JS URL discovery from a watch page uses Parser's
/// PLAYER_JS_PATTERNS + formatPlayer (`//…` -> `http://…`).
///
/// For the n parameter, the recovered `o.eg1` supplier chain runs
/// (see the module doc), through the shared [`Zf5Stage`] facade and
/// the WebView bridge seam (unavailable by default on desktop, as in
/// the Kotlin primary constructor).
pub struct PlayerJsManager {
    transport: Arc<dyn HttpTransport>,
    js_engine: Arc<dyn JsEngine>,
    watch_page_fetcher: WatchPageFetcher,
    n_function_name_resolver: Arc<dyn NFunctionNameResolver>,
    web_view_bridge: Arc<dyn WebViewDecipherBridge>,
    zf5: Arc<Zf5Stage>,
    states: Mutex<HashMap<String, Arc<PlayerState>>>,
}

impl PlayerJsManager {
    /// Default/global player id literal from a.java (`c8d.a("9f4cc5e4")`
    /// keying).
    pub const DEFAULT_PLAYER_ID: &'static str = "9f4cc5e4";

    const MAX_FAILURES: u32 = 5;
    const BLOCK_MILLIS: i64 = 5 * 60 * 1000;
    const CACHED_FAILURE_MILLIS: i64 = 30 * 60 * 1000;
    const LOCK_TIMEOUT_MILLIS: u64 = 15_000;

    /// Manager with the default resolver
    /// ([`PatternNFunctionNameResolver`], as in the Kotlin primary
    /// constructor's default argument).
    pub fn new(
        transport: Arc<dyn HttpTransport>,
        js_engine: Arc<dyn JsEngine>,
        watch_page_fetcher: WatchPageFetcher,
    ) -> Self {
        Self::with_resolver(
            transport,
            js_engine,
            watch_page_fetcher,
            Arc::new(PatternNFunctionNameResolver),
        )
    }

    pub fn with_resolver(
        transport: Arc<dyn HttpTransport>,
        js_engine: Arc<dyn JsEngine>,
        watch_page_fetcher: WatchPageFetcher,
        n_function_name_resolver: Arc<dyn NFunctionNameResolver>,
    ) -> Self {
        Self::with_bridge(
            transport,
            js_engine,
            watch_page_fetcher,
            n_function_name_resolver,
            Arc::new(UnavailableWebViewDecipherBridge),
        )
    }

    /// Full constructor with a host-provided WebView decipher bridge
    /// (the Kotlin primary constructor's `webViewDecipherBridge`
    /// parameter; desktop hosts that have no WebView use
    /// [`Self::with_resolver`]'s unavailable default).
    pub fn with_bridge(
        transport: Arc<dyn HttpTransport>,
        js_engine: Arc<dyn JsEngine>,
        watch_page_fetcher: WatchPageFetcher,
        n_function_name_resolver: Arc<dyn NFunctionNameResolver>,
        web_view_bridge: Arc<dyn WebViewDecipherBridge>,
    ) -> Self {
        let zf5 = Arc::new(Zf5Stage::new(js_engine.clone()));
        PlayerJsManager {
            transport,
            js_engine,
            watch_page_fetcher,
            n_function_name_resolver,
            web_view_bridge,
            zf5,
            states: Mutex::new(HashMap::new()),
        }
    }

    /// Player-id key for a base.js URL (see the class doc).
    pub fn player_id_for(player_url: Option<&str>) -> String {
        let Some(player_url) = player_url.filter(|u| !is_blank(u)) else {
            return Self::DEFAULT_PLAYER_ID.to_string();
        };
        if let Some(m) = player_id_segment_pattern().captures(player_url) {
            return m[1].to_string();
        }
        sha256_hex(player_url.as_bytes())
    }

    fn state_for(&self, player_url: Option<&str>) -> Arc<PlayerState> {
        let key = Self::player_id_for(player_url);
        let mut states = self.states.lock().expect("player states poisoned");
        states
            .entry(key)
            .or_insert_with(|| {
                Arc::new(PlayerState {
                    inner: tokio::sync::Mutex::new(PlayerStateInner::new()),
                })
            })
            .clone()
    }

    /// First PLAYER_JS_PATTERNS match in a watch/embed page,
    /// formatPlayer-applied.
    pub fn find_player_js_url(&self, page_html: &str) -> Option<String> {
        for pattern in player_js_patterns() {
            let Some(m) = pattern.captures(page_html) else {
                continue;
            };
            let raw = &m[1];
            if raw.is_empty() {
                return None;
            }
            return Some(if let Some(rest) = raw.strip_prefix("//") {
                format!("http://{rest}")
            } else {
                raw.to_string()
            });
        }
        None
    }

    /// Discover the player JS URL for a video via the watch page.
    pub async fn discover_player_url(&self, video_id: &str) -> Option<String> {
        let page = (self.watch_page_fetcher)(video_id.to_string()).await;
        self.find_player_js_url(&page)
    }

    // -- failure decay helpers (a.e / a.s / a.u / a.w / a.x) -----------

    fn expire_cached_failure(state: &mut PlayerStateInner) {
        if state.cached_failure.is_none() {
            return;
        }
        if now_ms() - state.cached_failure_at_ms >= Self::CACHED_FAILURE_MILLIS {
            state.cached_failure = None;
            state.js = None;
        }
    }

    async fn record_fetch_failure(state: &PlayerState) {
        let mut inner = state.inner.lock().await;
        inner.failure_count += 1;
        inner.last_failure_at_ms = now_ms();
    }

    fn is_blocked(state: &PlayerStateInner) -> bool {
        state.failure_count >= Self::MAX_FAILURES
            && now_ms() - state.last_failure_at_ms < Self::BLOCK_MILLIS
    }

    fn cache_failure(state: &mut PlayerStateInner, e: PlayerJsException) {
        state.cached_failure = Some(e);
        state.cached_failure_at_ms = now_ms();
    }

    /// a.z/a.t: drop the base.js source once STS + sig + n are all
    /// obtained.
    fn maybe_drop_js(state: &mut PlayerStateInner) {
        if state.sts.is_some()
            && (state.sig_script.is_some() || state.sig_func_name.is_some())
            && state.n_succeeded
        {
            state.js = None;
        }
    }

    // -- base.js fetch (a.f) -------------------------------------------

    async fn ensure_js(
        &self,
        player_url: &str,
        state: &Arc<PlayerState>,
    ) -> Result<String, PlayerJsException> {
        {
            let mut inner = state.inner.lock().await;
            if let Some(js) = &inner.js {
                return Ok(js.clone());
            }
            Self::expire_cached_failure(&mut inner);
            if let Some(failure) = &inner.cached_failure {
                return Err(failure.clone());
            }
            if Self::is_blocked(&inner) {
                return Err(PlayerJsException::new(
                    "js code extract blocked by decay window",
                ));
            }
        }
        // The fetch runs under the per-player lock with a 15 s
        // timeout, mirroring `withTimeoutOrNull(LOCK_TIMEOUT_MILLIS)`
        // around `mutex.withLock { … }`. Transport failures surface
        // through the seam as ExtractionException and are wrapped
        // with their message, as the source wraps generic exceptions.
        let fetch = async {
            let mut inner = state.inner.lock().await;
            if let Some(js) = &inner.js {
                return Ok(js.clone());
            }
            if is_blank(player_url) {
                return Err(PlayerJsException::new(
                    "JavaScript base player's code is empty",
                ));
            }
            let text = self
                .transport
                .get_text(player_url, Vec::new())
                .await
                .map_err(|e| PlayerJsException::new(e.message))?;
            if text.is_empty() {
                return Err(PlayerJsException::new(
                    "JavaScript base player's code is empty",
                ));
            }
            inner.js = Some(text.clone());
            inner.failure_count = 0;
            Ok(text)
        };
        match tokio::time::timeout(Duration::from_millis(Self::LOCK_TIMEOUT_MILLIS), fetch).await {
            Ok(Ok(text)) => Ok(text),
            Ok(Err(e)) => {
                Self::record_fetch_failure(state).await;
                Err(e)
            }
            Err(_) => {
                Self::record_fetch_failure(state).await;
                Err(PlayerJsException::new("tryLock timeout"))
            }
        }
    }

    // -- public API -----------------------------------------------------

    /// a.l/a.h: the signature timestamp from base.js, cached per
    /// player.
    pub async fn signature_timestamp(
        &self,
        player_url: &str,
    ) -> Result<Option<i64>, PlayerJsException> {
        if is_blank(player_url) {
            return Ok(None);
        }
        let state = self.state_for(Some(player_url));
        {
            let mut inner = state.inner.lock().await;
            if let Some(sts) = inner.sts {
                return Ok(Some(sts));
            }
            Self::expire_cached_failure(&mut inner);
            if let Some(failure) = &inner.cached_failure {
                return Err(failure.clone());
            }
        }
        let js = self.ensure_js(player_url, &state).await?;
        let matched = sts_pattern()
            .captures(&js)
            .or_else(|| sts_fallback_pattern().captures(&js));
        let value = matched.and_then(|m| m[1].parse::<i64>().ok());
        let Some(value) = value else {
            let e = PlayerJsException::new(
                "Could not extract signature timestamp from JavaScript code",
            );
            let mut inner = state.inner.lock().await;
            Self::cache_failure(&mut inner, e.clone());
            return Err(e);
        };
        let mut inner = state.inner.lock().await;
        inner.sts = Some(value);
        Self::maybe_drop_js(&mut inner);
        Ok(Some(value))
    }

    /// a.b (standalone path of a.a): build the deobfuscation script
    /// once per player (a.g, with its failure cached like the
    /// original's `e` field) and run it through the [`JsEngine`].
    pub async fn decipher_signature(
        &self,
        player_url: &str,
        encrypted_sig: &str,
    ) -> Result<String, PlayerJsException> {
        let state = self.state_for(Some(player_url));
        {
            let inner = state.inner.lock().await;
            if let Some(failure) = &inner.sig_build_failure {
                return Err(failure.clone());
            }
        }
        let js = self.ensure_js(player_url, &state).await?;
        {
            let mut inner = state.inner.lock().await;
            if inner.sig_func_name.is_none() {
                if let Ok(sig) = SigFunctionLocator::locate(&js) {
                    inner.sig_func_name = Some(sig.func_name.clone());
                    inner.sig_signature = Some(sig);
                }
            }
        }
        let script = {
            let inner = state.inner.lock().await;
            inner.sig_script.clone()
        };
        let script = match script {
            Some(script) => script,
            None => {
                let engine = self.js_engine.clone();
                let validate = move |source: &str| engine.compile(source);
                match PlayerScriptAssembler::build_deobfuscation_script(&js, Some(&validate)) {
                    Ok(built) => {
                        let mut inner = state.inner.lock().await;
                        inner.sig_script = Some(built.clone());
                        built
                    }
                    Err(e) => {
                        let mut inner = state.inner.lock().await;
                        inner.sig_build_failure = Some(e.clone());
                        return Err(e);
                    }
                }
            }
        };
        // zf5.b (see the module doc): execute + invoke `deobfuscate`.
        let result = self
            .js_engine
            .call_function(&script, "deobfuscate", encrypted_sig)
            .map_err(|_| {
                PlayerJsException::new(
                    "Could not run signature parameter deobfuscation JavaScript function",
                )
            })?;
        Ok(result.unwrap_or_default())
    }

    /// a.m/a.d + deobfuscation/a: rewrite one obfuscated `n` value.
    /// Results are cached per player instance (a.a map in the
    /// original). A result equal to the input is rejected with the
    /// source's exact message.
    ///
    /// The Kotlin body runs the recovered `o.eg1` supplier chain;
    /// so does this port (R4, [`Self::run_nsig_chain`]), and a
    /// winning standalone leg's script/name are cached on the state
    /// for the fast path above, exactly as the Kotlin chain's
    /// winner caching does.
    pub async fn decipher_n_param(
        &self,
        player_url: &str,
        n_value: &str,
    ) -> Result<String, PlayerJsException> {
        let state = self.state_for(Some(player_url));
        {
            let inner = state.inner.lock().await;
            if let Some(cached) = inner.n_cache.get(n_value) {
                return Ok(cached.clone());
            }
        }
        let js = self.ensure_js(player_url, &state).await?;
        {
            let inner = state.inner.lock().await;
            if let Some(failure) = &inner.n_build_failure {
                return Err(failure.clone());
            }
        }
        let result = self.run_n_value(&js, &state, n_value).await;
        let result = match result {
            Ok(result) => result,
            Err(e) => {
                let mut inner = state.inner.lock().await;
                inner.n_build_failure = Some(e.clone());
                return Err(e);
            }
        };
        if result == n_value {
            return Err(PlayerJsException::new(
                "deobfuscated param is same as obfuscated!!!",
            ));
        }
        {
            let mut inner = state.inner.lock().await;
            inner.n_cache.insert(n_value.to_string(), result.clone());
            inner.n_succeeded = true;
            Self::maybe_drop_js(&mut inner);
        }
        Ok(result)
    }

    /// One n deobfuscation attempt: the cached-script fast path, or
    /// the per-player `o.eg1` chain ([`Self::run_nsig_chain`]).
    async fn run_n_value(
        &self,
        js: &str,
        state: &Arc<PlayerState>,
        n_value: &str,
    ) -> Result<String, PlayerJsException> {
        let (cached_script, cached_name) = {
            let inner = state.inner.lock().await;
            (inner.n_script.clone(), inner.n_func_name.clone())
        };
        if let (Some(script), Some(name)) = (cached_script, cached_name) {
            // A previous run already produced this player's script;
            // execution failure here is final, as in the source.
            return self
                .run_n_script(&script, &name, n_value)
                .await?
                .ok_or_else(|| {
                    PlayerJsException::new(
                        "Could not run throttling parameter deobfuscation JavaScript function",
                    )
                });
        }
        self.run_nsig_chain(js, state, n_value).await
    }

    /// Kotlin `runNsigChain`: build the `o.eg1` chain once per
    /// player state (znc "webview" through the bridge seam, vd7
    /// "new_pipe" with the injected resolver, iz1 "dlp",
    /// t2d "youtube_js" — [`Eg1NsigChain::standard`]), run it on the
    /// located sig signature, and copy a standalone winner's
    /// script/name onto the state for the fast path above (a znc win
    /// has no standalone script to cache).
    async fn run_nsig_chain(
        &self,
        js: &str,
        state: &Arc<PlayerState>,
        n_value: &str,
    ) -> Result<String, PlayerJsException> {
        let sig = {
            let inner = state.inner.lock().await;
            inner.sig_signature.clone()
        };
        let sig = match sig {
            Some(sig) => sig,
            None => {
                let sig = SigFunctionLocator::locate(js)?;
                let mut inner = state.inner.lock().await;
                inner.sig_signature = Some(sig.clone());
                inner.sig_func_name = Some(sig.func_name.clone());
                sig
            }
        };
        let chain = {
            let mut inner = state.inner.lock().await;
            if inner.nsig_chain.is_none() {
                inner.nsig_chain = Some(Arc::new(Eg1NsigChain::standard(
                    self.web_view_bridge.clone(),
                    self.n_function_name_resolver.clone(),
                    self.zf5.clone(),
                    sig.func_name.clone(),
                )));
            }
            inner.nsig_chain.clone().expect("chain built above")
        };
        let input = DeobfuscationInput {
            player_code: js.to_string(),
            known_signature: Some(sig),
        };
        let result = chain
            .run(&input, n_value)
            .await
            .map_err(|e| e.to_player_js())?;
        if let Some((script, name)) = chain.winning_script_and_name() {
            let mut inner = state.inner.lock().await;
            inner.n_script = script;
            inner.n_func_name = name;
        }
        Ok(result)
    }

    /// Run one n script on the standalone engine (`zf5.b`; see the
    /// module doc); None/empty = no result.
    async fn run_n_script(
        &self,
        script: &str,
        func_name: &str,
        n_value: &str,
    ) -> Result<Option<String>, PlayerJsException> {
        let result = self
            .js_engine
            .call_function(script, func_name, n_value)
            .map_err(|_| {
                PlayerJsException::new(
                    "Could not run throttling parameter deobfuscation JavaScript function",
                )
            })?;
        Ok(result.filter(|r| !r.is_empty()))
    }
}

// ---------------------------------------------------------------------------
// Per-format driver (Parser.decipherLocal / resolveNParam)
// ---------------------------------------------------------------------------

/// The boxed future returned by [`SignatureDecipherer::decipher_formats`].
pub type DecipherFuture<'a> =
    Pin<Box<dyn Future<Output = ExtractResult<ExtractedMediaInfo>> + Send + 'a>>;

/// Applies sig + nsig deciphering to every format of an extraction
/// result (Kotlin interface `SignatureDecipherer`).
pub trait SignatureDecipherer: Send + Sync {
    fn decipher_formats<'a>(&'a self, info: ExtractedMediaInfo) -> DecipherFuture<'a>;
}

/// Video id from watch / youtu.be / shorts / live / embed / reel / v
/// URLs; None for non-video URLs. Mirror of
/// `YouTubeExtractor.parseVideoId` (its home file lands in a later
/// wave; the decipherer's player-URL fallback needs it here), with
/// the source's verbatim pattern table.
fn parse_video_id(url: &str) -> Option<String> {
    static PATTERNS: OnceLock<Vec<Regex>> = OnceLock::new();
    let patterns = PATTERNS.get_or_init(|| {
        vec![
            Regex::new(r"[?&]v=([A-Za-z0-9_-]{11})").expect("static video-id pattern 1"),
            Regex::new(r"youtu\.be/([A-Za-z0-9_-]{11})").expect("static video-id pattern 2"),
            Regex::new(r"/(?:shorts|live|embed|reel|v)/([A-Za-z0-9_-]{11})")
                .expect("static video-id pattern 3"),
        ]
    });
    for pattern in patterns {
        if let Some(m) = pattern.captures(url) {
            return Some(m[1].to_string());
        }
    }
    None
}

/// `Parser.decipherLocal` port: for each cipher-carrying format,
/// decipher the signature and append it under the format's `sp`
/// parameter name to the base URL taken from the cipher's `url=`
/// part; then rewrite the `n` query parameter of every format URL.
/// Failures are wrapped exactly like the original:
/// `ExtractionException(OTHER, ERR_DECIPHER=7, "local decipher fail
/// sig: …" / "local decipher fail n: …")`, which fails the calling
/// client attempt in the extractor sweep.
///
/// Formats are deduplicated across the all/quick lists (the same
/// Kotlin instance may appear in several lists; Rust formats are
/// values, so deduplication is by value equality — the decipher is
/// deterministic per format content, so the outcome is the same) and
/// each list is rebuilt from the deciphered copies. Formats without
/// a cipher pass through untouched except for the `n` rewrite,
/// mirroring `resolveNParam`.
pub struct PlayerJsDecipherer {
    manager: Arc<PlayerJsManager>,
}

impl PlayerJsDecipherer {
    pub fn new(manager: Arc<PlayerJsManager>) -> Self {
        PlayerJsDecipherer { manager }
    }

    /// Query-string split with URL-decoding, as in the K1 parser
    /// (Kotlin companion `parseQueryString`).
    pub fn parse_query_string(qs: &str) -> HashMap<String, String> {
        let mut out = HashMap::new();
        for pair in qs.split('&') {
            if pair.is_empty() {
                continue;
            }
            match pair.find('=') {
                None => {
                    out.insert(Self::url_decode(pair), String::new());
                }
                Some(idx) => {
                    out.insert(
                        Self::url_decode(&pair[..idx]),
                        Self::url_decode(&pair[idx + 1..]),
                    );
                }
            }
        }
        out
    }

    /// Raw (still-encoded) value of a query parameter, or None when
    /// absent (Kotlin companion `rawQueryParam`).
    pub fn raw_query_param(url: &str, name: &str) -> Option<String> {
        let qs = url.split_once('?').map(|(_, rest)| rest).unwrap_or("");
        if qs.is_empty() {
            return None;
        }
        for pair in qs.split('&') {
            let Some(idx) = pair.find('=') else {
                continue;
            };
            if Self::url_decode(&pair[..idx]) == name {
                return Some(pair[idx + 1..].to_string());
            }
        }
        None
    }

    /// Kotlin companion `urlDecode`: `URLDecoder.decode(s, "UTF-8")`,
    /// falling back to the input itself on any failure.
    pub fn url_decode(s: &str) -> String {
        let bytes = s.as_bytes();
        let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            match bytes[i] {
                b'+' => {
                    out.push(b' ');
                    i += 1;
                }
                b'%' => {
                    let hex = |b: u8| -> Option<u8> {
                        match b {
                            b'0'..=b'9' => Some(b - b'0'),
                            b'a'..=b'f' => Some(b - b'a' + 10),
                            b'A'..=b'F' => Some(b - b'A' + 10),
                            _ => None,
                        }
                    };
                    if i + 2 >= bytes.len() {
                        return s.to_string();
                    }
                    match (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                        (Some(hi), Some(lo)) => {
                            out.push(hi * 16 + lo);
                            i += 3;
                        }
                        _ => return s.to_string(),
                    }
                }
                b => {
                    out.push(b);
                    i += 1;
                }
            }
        }
        String::from_utf8(out).unwrap_or_else(|_| s.to_string())
    }
}

/// Rewrite the `n` param of `url`; the wrapped ERR_DECIPHER failure
/// on error (Kotlin `PlayerJsDecipherer.rewriteNParam`).
async fn rewrite_n_param(
    manager: &PlayerJsManager,
    url: &str,
    player_url: &str,
) -> ExtractResult<String> {
    let Some(raw_n) = PlayerJsDecipherer::raw_query_param(url, "n") else {
        return Ok(url.to_string());
    };
    if raw_n.is_empty() {
        return Ok(url.to_string());
    }
    let plain = manager
        .decipher_n_param(player_url, &PlayerJsDecipherer::url_decode(&raw_n))
        .await
        .map_err(|e| {
            ExtractionException::new(
                ExtractError::Other,
                codes::ERR_DECIPHER,
                format!("local decipher fail n: {}", e.message),
            )
        })?;
    // a.m replaces the obfuscated value substring in the full URL.
    Ok(url.replace(&raw_n, &plain))
}

impl SignatureDecipherer for PlayerJsDecipherer {
    fn decipher_formats<'a>(&'a self, info: ExtractedMediaInfo) -> DecipherFuture<'a> {
        let manager = self.manager.clone();
        Box::pin(async move {
            // Ordered unique formats across the three lists.
            let mut ordered: Vec<FormatOption> = Vec::new();
            for list in [
                &info.all_formats,
                &info.quick_video_formats,
                &info.quick_music_formats,
            ] {
                for format in list.iter() {
                    if !ordered.contains(format) {
                        ordered.push(format.clone());
                    }
                }
            }
            let mut deciphered: Vec<FormatOption> = ordered.clone();

            // Player URL fallback: formats parsed without a playerUrl
            // resolve one from the watch page, once per
            // decipher_formats call.
            let needs_fallback = ordered.iter().any(|format| {
                is_blank(&format.player_url)
                    && (format.requires_decipher
                        || format
                            .download_url
                            .as_deref()
                            .map(|u| !is_blank(u))
                            .unwrap_or(false))
            });
            let fallback_player_url = if needs_fallback {
                match parse_video_id(&info.url) {
                    Some(video_id) => manager.discover_player_url(&video_id).await,
                    None => None,
                }
            } else {
                None
            };
            let player_url_for = |format: &FormatOption| -> String {
                if is_blank(&format.player_url) {
                    fallback_player_url.clone().unwrap_or_default()
                } else {
                    format.player_url.clone()
                }
            };

            // Pass 1 — signatures (decipherLocal's per-format loop).
            for (i, format) in ordered.iter().enumerate() {
                if !format.requires_decipher || format.encrypted_signature.is_empty() {
                    continue;
                }
                let cipher_parts = PlayerJsDecipherer::parse_query_string(&format.signature_cipher);
                let base_url = match cipher_parts
                    .get("url")
                    .cloned()
                    .or_else(|| format.download_url.clone())
                {
                    Some(url) => url,
                    None => {
                        return Err(ExtractionException::new(
                            ExtractError::Other,
                            codes::ERR_DECIPHER,
                            "local decipher fail sig: missing base url in signatureCipher",
                        ));
                    }
                };
                let sp = if is_blank(&format.signature_parameter) {
                    cipher_parts
                        .get("sp")
                        .cloned()
                        .unwrap_or_else(|| "sig".to_string())
                } else {
                    format.signature_parameter.clone()
                };
                let encrypted = if is_blank(&format.encrypted_signature) {
                    cipher_parts
                        .get("s")
                        .cloned()
                        .or_else(|| cipher_parts.get("sig").cloned())
                        .unwrap_or_default()
                } else {
                    format.encrypted_signature.clone()
                };
                let plain = manager
                    .decipher_signature(&player_url_for(format), &encrypted)
                    .await
                    .map_err(|e| {
                        ExtractionException::new(
                            ExtractError::Other,
                            codes::ERR_DECIPHER,
                            format!("local decipher fail sig: {}", e.message),
                        )
                    })?;
                let sep = if base_url.contains('?') { "&" } else { "?" };
                let new_url = format!("{base_url}{sep}{sp}={plain}");
                deciphered[i].download_url = Some(new_url.clone());
                deciphered[i].play_url = Some(new_url);
                deciphered[i].requires_decipher = false;
            }

            // Pass 2 — n-parameter rewrite (resolveNParam, over every
            // format URL).
            for item in deciphered.iter_mut().take(ordered.len()) {
                let current = item.clone();
                let Some(url) = current.download_url.clone().filter(|u| !is_blank(u)) else {
                    continue;
                };
                let rewritten = rewrite_n_param(&manager, &url, &player_url_for(&current)).await?;
                if rewritten != url {
                    item.download_url = Some(rewritten.clone());
                    if let Some(p) = current.play_url.clone() {
                        item.play_url = Some(if p == url {
                            rewritten
                        } else {
                            rewrite_n_param(&manager, &p, &player_url_for(&current)).await?
                        });
                    }
                }
            }

            let rebuild = |list: &[FormatOption]| -> Vec<FormatOption> {
                list.iter()
                    .map(|format| {
                        ordered
                            .iter()
                            .position(|o| o == format)
                            .map(|pos| deciphered[pos].clone())
                            .unwrap_or_else(|| format.clone())
                    })
                    .collect()
            };

            let new_all = rebuild(&info.all_formats);
            let mut direct_play = info.direct_play_url.clone();
            if direct_play.is_none() {
                direct_play = new_all
                    .iter()
                    .find(|f| {
                        f.group == MediaKind::Video
                            && !f.acodec.is_empty()
                            && f.acodec != "none"
                            && f.download_url
                                .as_deref()
                                .map(|u| !is_blank(u))
                                .unwrap_or(false)
                    })
                    .and_then(|f| f.download_url.clone());
            }
            let mut direct_audio = info.direct_audio_url.clone();
            if direct_audio.is_none() {
                direct_audio = new_all
                    .iter()
                    .find(|f| {
                        f.group == MediaKind::Audio
                            && f.download_url
                                .as_deref()
                                .map(|u| !is_blank(u))
                                .unwrap_or(false)
                    })
                    .and_then(|f| f.download_url.clone());
            }

            Ok(ExtractedMediaInfo {
                quick_music_formats: rebuild(&info.quick_music_formats),
                quick_video_formats: rebuild(&info.quick_video_formats),
                all_formats: new_all,
                direct_play_url: direct_play,
                direct_audio_url: direct_audio,
                ..info
            })
        })
    }
}

// ---------------------------------------------------------------------------
// Tests (translated from SignatureDeciphererTests.kt)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_engine::JsValue;
    use crate::transport::{HttpResponse, ResponseFuture, TextFuture};

    const PLAYER_URL: &str =
        "https://www.youtube.com/s/player/abc123/player_ias.vflset/en_US/base.js";

    // Classic split-based sig function (patterns 6/7 shape) +
    // transform object accessed via bracket notation, as b.h/b.f
    // expect.
    const SIG_FIXTURE_JS: &str = r#"var XY={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()}};
var XY2=function(a){a=a.split("");XY[0](a,2);return a.join("")};"#;

    const BASE_JS: &str = r#"var XY={ab:function(a,b){a.splice(0,b)},cd:function(a){a.reverse()}};
var XY2=function(a){a=a.split("");XY[0](a,2);return a.join("")};
var NF=function(a){return a.split("").reverse().join("")};
var yt={signatureTimestamp:19999};"#;

    /// Records every script it is asked to run; returns canned
    /// transforms.
    struct FakeJsEngine {
        scripts: Mutex<Vec<String>>,
        sig_result: String,
        n_result: String,
    }

    impl FakeJsEngine {
        fn new() -> Self {
            FakeJsEngine {
                scripts: Mutex::new(Vec::new()),
                sig_result: "DECIPHERED".to_string(),
                n_result: "n-deciphered".to_string(),
            }
        }
    }

    impl JsEngine for FakeJsEngine {
        fn evaluate(&self, script: &str) -> Result<Option<JsValue>, JsEngineException> {
            self.scripts
                .lock()
                .expect("scripts poisoned")
                .push(script.to_string());
            Ok(None)
        }

        fn compile(&self, _script: &str) -> Result<(), JsEngineException> {
            Ok(())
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
                .push(script.to_string());
            Ok(Some(if function_name == "deobfuscate" {
                self.sig_result.clone()
            } else {
                self.n_result.clone()
            }))
        }
    }

    /// Serves a fixed body for every GET and counts the calls.
    struct FakeTransport {
        body: String,
        get_calls: Mutex<u32>,
    }

    impl HttpTransport for FakeTransport {
        fn get_text<'a>(
            &'a self,
            _url: &'a str,
            _headers: Vec<(String, String)>,
        ) -> TextFuture<'a> {
            *self.get_calls.lock().expect("get_calls poisoned") += 1;
            let body = self.body.clone();
            Box::pin(async move { Ok(body) })
        }

        fn post<'a>(
            &'a self,
            _url: &'a str,
            _headers: Vec<(String, String)>,
            _body: String,
        ) -> ResponseFuture<'a> {
            Box::pin(async move {
                Ok(HttpResponse {
                    status: 200,
                    body: String::new(),
                })
            })
        }
    }

    fn manager_with(
        engine: Arc<FakeJsEngine>,
        body: &str,
    ) -> (PlayerJsManager, Arc<FakeTransport>) {
        let transport = Arc::new(FakeTransport {
            body: body.to_string(),
            get_calls: Mutex::new(0),
        });
        let fetcher: WatchPageFetcher =
            Arc::new(|_video_id: String| -> WatchPageFuture { Box::pin(async { String::new() }) });
        let resolver: Arc<dyn NFunctionNameResolver> =
            Arc::new(|_: &str, _: &str| Some("NF".to_string()));
        let manager = PlayerJsManager::with_resolver(transport.clone(), engine, fetcher, resolver);
        (manager, transport)
    }

    // (a) Locator finds the classic split-based function; the
    // assembler builds a script containing function source +
    // transform object + wrapper.
    #[test]
    fn locator_finds_classic_split_function_and_assembler_builds_script() {
        let sig = SigFunctionLocator::locate(SIG_FIXTURE_JS).expect("locate succeeds");
        assert_eq!("XY2", sig.func_name);
        assert_eq!(vec![SigArg::Input], sig.args);
        assert!(!SigFunctionLocator::is_url_helper(&sig));

        let script = PlayerScriptAssembler::build_deobfuscation_script(SIG_FIXTURE_JS, None)
            .expect("build succeeds");
        assert!(
            script.contains("var XY={"),
            "script should embed the transform object: {script}"
        );
        assert!(
            script.contains("XY2=function(a)"),
            "script should embed the function source: {script}"
        );
        assert!(
            script.contains("function deobfuscate(a){return XY2(a);}"),
            "script should end with the deobfuscate wrapper: {script}"
        );
    }

    // (b) Garbage input -> the source's exact failure message.
    #[test]
    fn locator_throws_exact_message_on_garbage() {
        let thrown = SigFunctionLocator::locate("garbage !!! no decipher function here")
            .expect_err("garbage must not locate");
        assert_eq!(
            "Could not find deobfuscation function with any of the known patterns",
            thrown.message
        );
    }

    // (c) URL_HELPER fixture (pattern 1 shape) -> the assembler
    // refuses with the source's exact WebView-required message.
    #[test]
    fn url_helper_signature_is_refused_standalone() {
        let js = r#"var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"#;
        let sig = SigFunctionLocator::locate(js).expect("locate succeeds");
        assert_eq!("AB", sig.func_name);
        assert!(SigFunctionLocator::is_url_helper(&sig));

        let thrown = PlayerScriptAssembler::build_deobfuscation_script(js, None)
            .expect_err("URL helper must be refused");
        assert_eq!(
            "URL helper sig format requires WebView execution, not standalone JS",
            thrown.message
        );
    }

    // Pattern 2 (b.m) + b.c argument rendering, incl. the
    // more-than-3-inputs failure.
    #[test]
    fn locator_constant_input_pattern_and_render_args() {
        let sig = SigFunctionLocator::locate("a&&(a=XY(42,decodeURIComponent)(a))")
            .expect("locate succeeds");
        assert_eq!("XY", sig.func_name);
        assert_eq!(
            vec![SigArg::Constant("42".to_string()), SigArg::Input],
            sig.args
        );
        assert_eq!(
            "42,a",
            PlayerScriptAssembler::render_args(&sig).expect("render succeeds")
        );

        let single = JsFuncSignature {
            func_name: "F".to_string(),
            args: vec![SigArg::Input],
        };
        assert_eq!(
            "a",
            PlayerScriptAssembler::render_args(&single).expect("render succeeds")
        );

        let four_inputs = JsFuncSignature {
            func_name: "F".to_string(),
            args: vec![SigArg::Input, SigArg::Input, SigArg::Input, SigArg::Input],
        };
        let thrown = PlayerScriptAssembler::render_args(&four_inputs)
            .expect_err("a fourth input must throw");
        assert_eq!("input argument count is more than 3", thrown.message);
    }

    // (d) FunctionExtractor: params/body extraction + brace-balance
    // truncation.
    #[test]
    fn function_extractor_brace_balance() {
        // Balance truncation stops at the matching close, ignoring
        // trailing text.
        assert_eq!(
            "{a{b}c}",
            PlayerScriptAssembler::truncate_at_brace_balance("{a{b}c}extra")
        );

        let (params, body) =
            NFunctionExtractor::extract_function_parts("var NF=function(a){return a}", "NF")
                .expect("extraction succeeds");
        assert_eq!("a", params);
        assert_eq!("{return a}", body);
        assert_eq!(
            "NF=function(a){return a}",
            NFunctionExtractor::extract_function("var NF=function(a){return a}", "NF")
                .expect("extraction succeeds")
        );

        // Faithful quirk of the source: the body group is lazy
        // (\{.*?\}), so a body whose first closing brace is an inner
        // one is truncated there, and the balance pass (which never
        // reaches 0) returns it unchanged.
        assert_eq!(
            "NF=function(a){if(a){a=a+\"!\"}",
            NFunctionExtractor::extract_function("NF=function(a){if(a){a=a+\"!\"};return a}", "NF")
                .expect("extraction succeeds")
        );

        let not_found = NFunctionExtractor::extract_function("var NF=function(a){return a}", "ZZ")
            .expect_err("an absent function must throw");
        assert_eq!("Could not find JS function \"ZZ\"", not_found.message);
    }

    // (e) Full decipher pass with fake engines: cipher format gets
    // sig appended and n rewritten; a no-cipher format is untouched.
    #[tokio::test]
    async fn decipherer_rewrites_sig_and_n() {
        let engine = Arc::new(FakeJsEngine::new());
        let (manager, _transport) = manager_with(engine, BASE_JS);
        let decipherer = PlayerJsDecipherer::new(Arc::new(manager));

        let cipher_format = FormatOption {
            format_id: "137".to_string(),
            title: "720p (MP4)".to_string(),
            group: MediaKind::Video,
            container: "mp4".to_string(),
            height: 720,
            signature_cipher: "s=ABC&sp=sig&url=\
                https%3A%2F%2Frr.example%2Fvideoplayback%3Fitag%3D137%26n%3Dxyz"
                .to_string(),
            signature_parameter: "sig".to_string(),
            encrypted_signature: "ABC".to_string(),
            player_url: PLAYER_URL.to_string(),
            requires_decipher: true,
            download_url: None,
            play_url: None,
            ..FormatOption::default()
        };
        let plain_format = FormatOption {
            format_id: "140".to_string(),
            title: "M4A 128kbps".to_string(),
            group: MediaKind::Audio,
            container: "m4a".to_string(),
            download_url: Some("https://rr.example/videoplayback?itag=140".to_string()),
            play_url: Some("https://rr.example/videoplayback?itag=140".to_string()),
            ..FormatOption::default()
        };
        let info = ExtractedMediaInfo {
            all_formats: vec![cipher_format, plain_format.clone()],
            ..ExtractedMediaInfo::new("https://www.youtube.com/watch?v=dQw4w9WgXcQ", "fixture")
        };

        let result = decipherer
            .decipher_formats(info)
            .await
            .expect("decipher succeeds");
        let deciphered = &result.all_formats[0];
        assert!(!deciphered.requires_decipher);
        let url = deciphered.download_url.clone().expect("a download url");
        assert!(
            url.starts_with("https://rr.example/videoplayback?itag=137"),
            "base url kept: {url}"
        );
        assert!(
            url.contains("sig=DECIPHERED"),
            "deciphered sig appended: {url}"
        );
        assert!(url.contains("n=n-deciphered"), "n param rewritten: {url}");
        assert!(!url.contains("xyz"), "obfuscated n gone: {url}");
        assert_eq!(Some(url), deciphered.play_url);

        // The Kotlin test asserts identity (assertSame); Rust formats
        // are values, so the equivalent claim is value equality with
        // the untouched original.
        assert_eq!(plain_format, result.all_formats[1]);
    }

    // (g) Manager extracts + caches the signature timestamp from
    // base.js.
    #[tokio::test]
    async fn manager_extracts_signature_timestamp() {
        let engine = Arc::new(FakeJsEngine::new());
        let (manager, transport) = manager_with(engine, BASE_JS);
        assert_eq!(
            Some(19999),
            manager
                .signature_timestamp(PLAYER_URL)
                .await
                .expect("timestamp succeeds")
        );
        assert_eq!(
            Some(19999),
            manager
                .signature_timestamp(PLAYER_URL)
                .await
                .expect("timestamp succeeds")
        );
        // The second call is served from the per-player cache: the
        // player JS was fetched exactly once.
        assert_eq!(1, *transport.get_calls.lock().expect("get_calls poisoned"));
    }

    // Player-id keying (a.java / c8d): /player/<id>/ segment, else the
    // SHA-256 of the URL, else the default literal.
    #[test]
    fn manager_player_id_keying() {
        assert_eq!("abc123", PlayerJsManager::player_id_for(Some(PLAYER_URL)));
        assert_eq!(
            PlayerJsManager::DEFAULT_PLAYER_ID,
            PlayerJsManager::player_id_for(None)
        );
        assert_eq!("9f4cc5e4", PlayerJsManager::player_id_for(Some("  ")));
        let hashed = PlayerJsManager::player_id_for(Some("https://example.com/base.js"));
        assert_eq!(64, hashed.len());
        assert_eq!(sha256_hex(b"https://example.com/base.js"), hashed);
    }

    #[test]
    fn sha256_hex_known_vectors() {
        assert_eq!(
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
            sha256_hex(b"")
        );
        assert_eq!(
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad",
            sha256_hex(b"abc")
        );
    }

    // PLAYER_JS_PATTERNS + formatPlayer (`//…` -> `http://…`).
    #[test]
    fn find_player_js_url_formats_protocol_relative() {
        let (manager, _transport) = manager_with(Arc::new(FakeJsEngine::new()), BASE_JS);
        assert_eq!(
            Some("http://www.youtube.com/s/player/x/base.js".to_string()),
            manager.find_player_js_url(
                r#"<script src="//www.youtube.com/s/player/x/base.js"></script>"#
            )
        );
        assert_eq!(
            Some("https://www.youtube.com/s/player/y/base.js".to_string()),
            manager.find_player_js_url(r#"{"jsUrl":"https://www.youtube.com/s/player/y/base.js"}"#)
        );
        assert_eq!(None, manager.find_player_js_url("no player here"));
    }

    // (h) Direct unit tests for the l9d-based resolver
    // (PatternNFunctionNameResolver, the K5 port of o.l9d.java). Each
    // fixture is shaped against the recovered l9d.d semantics: the
    // l9d.c legacy-marker gate runs first, then the 8 l9d.d patterns
    // are tried in table order; a two-group winner resolves group 1
    // as a `var <name> = [...]` array and returns element group 2,
    // while the one-group pattern (pattern 5) returns group 1
    // directly. The sigFuncName argument is unused by l9d.b, as the
    // differing names passed below demonstrate.

    fn resolve_n(js: &str, sig_name: &str) -> Result<Option<String>, PlayerJsException> {
        PatternNFunctionNameResolver.resolve(js, sig_name)
    }

    #[test]
    fn l9d_legacy_marker_gate_rejects_player_code_without_markers() {
        for js in ["", "var x=1;var y=x+1;"] {
            let thrown = resolve_n(js, "SIGFUNC").expect_err("the gate must reject");
            assert_eq!(
                "skip legacy n function patterns: legacy markers absent in player code",
                thrown.message
            );
        }
        // hasLegacyMarker (l9d.d over the l9d.c list): each marker
        // alone opens the gate, unrelated code does not.
        assert!(PatternNFunctionNameResolver::has_legacy_marker(
            r#"var a="nn"[0];"#
        ));
        assert!(PatternNFunctionNameResolver::has_legacy_marker(
            r#"var a="n"[0];"#
        ));
        assert!(PatternNFunctionNameResolver::has_legacy_marker(
            "var a=String.fromCharCode(110);"
        ));
        assert!(PatternNFunctionNameResolver::has_legacy_marker(
            r#"x.get("n"))&&(y);"#
        ));
        assert!(!PatternNFunctionNameResolver::has_legacy_marker("var x=1;"));
        assert!(!PatternNFunctionNameResolver::has_legacy_marker(""));
    }

    #[test]
    fn l9d_marker_present_but_no_pattern_matches_is_wrapped() {
        let thrown = resolve_n(r#"var z="nn"[0];var nothing=1;"#, "SIGFUNC")
            .expect_err("no pattern must fail");
        assert_eq!(
            "Could not find deobfuscation function with any of the known patterns \
             in the base JavaScript player code",
            thrown.message
        );
    }

    // l9d pattern 1: null)&&(b=ARR[idx](x) — array-indexed form.
    #[test]
    fn l9d_pattern1_array_indexed() {
        let js = r#"var m="nn"[0];null)&&(b=NFARR[1](q);var NFARR=[zero,chosenOne,two];"#;
        assert_eq!(
            Some("chosenOne".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
        assert_eq!(
            Some("chosenOne".to_string()),
            resolve_n(js, "ANOTHER_SIG").expect("resolve")
        );
    }

    // l9d pattern 2: &&(b="nn"[...],c=a.get(b))&&(c=ARR[idx](x).
    #[test]
    fn l9d_pattern2_get_form_array_indexed() {
        let js = r#"var z="nn"[0];&&(b="nn"[xyz],c=a.get(b))&&(c=NARR[1](q));var NARR=[first,chosenTwo,third];"#;
        assert_eq!(
            Some("chosenTwo".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 3: f(x),a=b.c[d]||null)&&(a=ARR[idx](.
    #[test]
    fn l9d_pattern3_null_fallback_array_indexed() {
        let js = r#"var z="nn"[0];aa(bb),cc=dd.ee[ff]||null)&&(cc=FNARR[2](q);var FNARR=[a0,b1,chosenThree];"#;
        assert_eq!(
            Some("chosenThree".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 4: a="nn"[+b.c],d(e),f=g.h[i]||null)&&(ff=ARR[idx](.
    // Note: pattern 3's substring (the d(e),f=g.h[i]||null)&&(…) tail)
    // also matches this shape and is tried first, but it captures the
    // same candidate array and index as pattern 4, so the resolved
    // name is identical either way; the fixture pins the pattern-4
    // shape's outcome through resolve().
    #[test]
    fn l9d_pattern4_nn_indexed_form() {
        let js = r#"a="nn"[+b.c],d(e),f=g.h[i]||null)&&(ff=ARR4[1](q);var ARR4=[x,chosenFour,y];"#;
        assert_eq!(
            Some("chosenFour".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 5: a="nn"[+b.c],d=e.get(f))…||NAME("") — the only
    // one-group pattern, so group 1 is returned directly (no array).
    #[test]
    fn l9d_pattern5_single_group_direct_return() {
        let js = r#"a="nn"[+b.c],d=e.get(f))junk||chosenFive("");"#;
        assert_eq!(
            Some("chosenFive".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 6: a="nn"[+b.c],d=e.get(f))&&(d=ARR[idx](x).
    #[test]
    fn l9d_pattern6_nn_get_form_array_indexed() {
        let js = r#"a="nn"[+b.c],d=e.get(f))&&(d=ARR6[2](q);var ARR6=[x,y,chosenSix];"#;
        assert_eq!(
            Some("chosenSix".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 7: (a=String.fromCharCode(110),b=c.get(d))&&(e=ARR[idx](x).
    #[test]
    fn l9d_pattern7_from_char_code_array_indexed() {
        let js =
            r#"(a=String.fromCharCode(110),b=c.get(d))&&(e=ARR7[1](q);var ARR7=[x,chosenSeven];"#;
        assert_eq!(
            Some("chosenSeven".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // l9d pattern 8: .get("n"))&&(y=ARR[idx](x) — its prefix is
    // itself one of the legacy markers.
    #[test]
    fn l9d_pattern8_get_n_array_indexed() {
        let js = r#"x.get("n"))&&(y=ARR8[0](q);var ARR8=[chosenEight,z];"#;
        assert_eq!(
            Some("chosenEight".to_string()),
            resolve_n(js, "SIGFUNC").expect("resolve")
        );
    }

    // A winning pattern whose array index is out of range fails
    // through l9d.b's wrap, with the source's exact message.
    #[test]
    fn l9d_array_index_out_of_bounds_is_wrapped() {
        let thrown = resolve_n(
            r#"var z="nn"[0];null)&&(b=NFARR[9](q);var NFARR=[zero,one];"#,
            "SIGFUNC",
        )
        .expect_err("an out-of-range index must fail");
        assert_eq!(
            "Could not find deobfuscation function with any of the known patterns \
             in the base JavaScript player code",
            thrown.message
        );
    }
}
