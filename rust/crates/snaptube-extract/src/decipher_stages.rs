//! The recovered decipher stages as separate, individually testable
//! units, ported from the Kotlin `DecipherStages.kt` (Wave K8.2;
//! RE doc 04 §2/§3 + the deposited sources):
//!
//!  - [`Xr5Tokenizer`] — the minimal `o.xr5` token behaviour `yf5.a`'s
//!    brace-balance needs (see its doc for exactly what it covers).
//!  - [`Yf5`] — `o.yf5.a` VERBATIM (doc 04 §3.3), replacing the K2-era
//!    call-site reconstruction in `PlayerScriptAssembler` (here:
//!    [`crate::signature::PlayerScriptAssembler::extract_function_source`],
//!    whose plain brace-balance cut this module supersedes — see the
//!    integration note in the wave report).
//!  - [`Oe8Scripts`] — `o.oe8`, the WebView call-site script builders.
//!  - [`L9dSourceExtraction`] — `o.l9d.a` (function-source extraction),
//!    the candidate step of the `deobfuscation/a` template.
//!  - [`UrlHelperClassExtractor`] — `b.j`, the URL-helper (`g.*`)
//!    class extraction the `znc` leg falls back to.
//!  - [`Zf5Stage`] — `o.zf5`, the standalone-engine facade, with its
//!    compile step (`zf5.a`) distinct from execution (`zf5.b`).
//!
//! Decipher code here calls ONLY the [`JsEngine`] trait, never a
//! concrete engine (per the Extractor Port Program addendum in
//! `rust/CONTRACT.md`).
//!
//! One representation note: Kotlin `String` indices are UTF-16 code
//! units; this port indexes by Unicode scalar value (`char`). All
//! offsets in the player-JS shapes these stages run on are ASCII, so
//! the two coincide there; for non-BMP characters inside a function
//! body the returned substring is the same text either way, only the
//! internal counting differs.

use std::fmt;
use std::sync::{Arc, OnceLock};

use regex::Regex;

use crate::js_engine::{JsEngine, JsEngineException};
use crate::signature::{JsFuncSignature, PlayerJsException, SigFunctionLocator};

// ---------------------------------------------------------------------------
// o.xr5 — minimal tokenizer for yf5.a's brace balance
// ---------------------------------------------------------------------------

/// Token kinds of the minimal `o.xr5` port (Kotlin `Xr5TokenType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Xr5TokenType {
    Lc,
    Rc,
    Lp,
    Rp,
    Eof,
    Other,
}

/// One token: its type and the half-open source range `[start, end)`
/// (Kotlin `Xr5Token`; indices are `char` indices — see the module
/// doc).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Xr5Token {
    pub token_type: Xr5TokenType,
    pub start: usize,
    pub end: usize,
}

/// Minimal port of `o.xr5` (the `jsextractor` tokenizer) covering
/// EXACTLY what `yf5.a` consumes:
///
///  - the token stream's LC / EOF distinction and each token's end
///    offset (`xr5.h.c`, the offset `yf5` substrings at);
///  - brace/paren balance (`xr5.g()`: both stacks empty), with
///    `xr5.c` / `xr5.d`'s exact failure messages on unmatched closers
///    (including the source's "unmached" typo);
///  - enough lexical fidelity that braces inside strings, template
///    literals, regex literals and comments do NOT move the balance.
///
/// What it deliberately does NOT port: `xr5`'s full Token enum, its
/// 3-token history buffer (`xr5.d`) and the object-vs-block brace
/// classification (`xr5.e`'s CASE/COLON/RETURN logic) — none of those
/// change the balance outcome `yf5` observes; they only feed the
/// regex-vs-division disambiguation, which this port approximates
/// with a single `regex_allowed` flag carried from the previous
/// significant token (operand → division, operator/opener/keyword →
/// regex), the same decision `xr5.h()` makes for the token shapes
/// that occur in function bodies. Template literals are scanned to
/// their closing backtick (escapes honoured); `${…}` interpolations
/// are NOT tokenised, so braces inside an interpolation do not move
/// the balance — a documented divergence from a full tokenizer, safe
/// for the extracted player functions whose bodies do not rely on
/// it.
pub struct Xr5Tokenizer {
    input: Vec<char>,
    pos: usize,
    brace_stack: Vec<()>,
    paren_stack: Vec<()>,
    regex_allowed: bool,
}

impl Xr5Tokenizer {
    pub fn new(input: &str) -> Self {
        Xr5Tokenizer {
            input: input.chars().collect(),
            pos: 0,
            brace_stack: Vec::new(),
            paren_stack: Vec::new(),
            regex_allowed: true,
        }
    }

    /// `xr5.g()`: true iff both the brace and paren stacks are empty.
    pub fn is_balanced(&self) -> bool {
        self.brace_stack.is_empty() && self.paren_stack.is_empty()
    }

    /// `xr5.b()` + `xr5.i(token)`: read the next token, applying its
    /// stack effect.
    pub fn next_token(&mut self) -> Result<Xr5Token, PlayerJsException> {
        self.skip_whitespace_and_comments();
        if self.pos >= self.input.len() {
            return Ok(Xr5Token {
                token_type: Xr5TokenType::Eof,
                start: self.input.len(),
                end: self.input.len(),
            });
        }
        let start = self.pos;
        let c = self.input[self.pos];
        match c {
            '{' => {
                self.pos += 1;
                self.brace_stack.push(());
                self.regex_allowed = true;
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Lc,
                    start,
                    end: self.pos,
                })
            }
            '}' => {
                self.pos += 1;
                if self.brace_stack.is_empty() {
                    return Err(PlayerJsException::new(format!(
                        "unmatched closing brace at {start}"
                    )));
                }
                self.brace_stack.pop();
                self.regex_allowed = false;
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Rc,
                    start,
                    end: self.pos,
                })
            }
            '(' => {
                self.pos += 1;
                self.paren_stack.push(());
                self.regex_allowed = true;
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Lp,
                    start,
                    end: self.pos,
                })
            }
            ')' => {
                self.pos += 1;
                if self.paren_stack.is_empty() {
                    return Err(PlayerJsException::new(format!(
                        "unmached closing paren at {start}"
                    )));
                }
                self.paren_stack.pop();
                self.regex_allowed = false;
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Rp,
                    start,
                    end: self.pos,
                })
            }
            '\'' | '"' | '`' => {
                self.scan_string(c);
                self.regex_allowed = false;
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Other,
                    start,
                    end: self.pos,
                })
            }
            '/' => {
                // Comments were consumed by
                // skip_whitespace_and_comments, which runs before
                // every token; a '/' here is an operator or a regex
                // literal.
                if self.regex_allowed {
                    self.scan_regex();
                    self.regex_allowed = false;
                } else {
                    self.pos += 1;
                    if self.pos < self.input.len() && self.input[self.pos] == '=' {
                        self.pos += 1;
                    }
                    self.regex_allowed = true;
                }
                Ok(Xr5Token {
                    token_type: Xr5TokenType::Other,
                    start,
                    end: self.pos,
                })
            }
            _ => {
                if c.is_alphabetic() || c == '_' || c == '$' {
                    while self.pos < self.input.len()
                        && (self.input[self.pos].is_alphanumeric()
                            || self.input[self.pos] == '_'
                            || self.input[self.pos] == '$')
                    {
                        self.pos += 1;
                    }
                    let word: String = self.input[start..self.pos].iter().collect();
                    // Names (non-keywords) are operands; keywords are
                    // operators except the operand keywords
                    // (this/true/false/null/super): operand → division
                    // next, operator keyword → regex next.
                    self.regex_allowed = if OPERAND_KEYWORDS.contains(&word.as_str()) {
                        false
                    } else if KEYWORDS.contains(&word.as_str()) {
                        true
                    } else {
                        false
                    };
                    Ok(Xr5Token {
                        token_type: Xr5TokenType::Other,
                        start,
                        end: self.pos,
                    })
                } else if c.is_numeric()
                    || (c == '.'
                        && self.pos + 1 < self.input.len()
                        && self.input[self.pos + 1].is_numeric())
                {
                    while self.pos < self.input.len()
                        && (self.input[self.pos].is_alphanumeric()
                            || self.input[self.pos] == '.'
                            || self.input[self.pos] == '_')
                    {
                        self.pos += 1;
                    }
                    self.regex_allowed = false;
                    Ok(Xr5Token {
                        token_type: Xr5TokenType::Other,
                        start,
                        end: self.pos,
                    })
                } else {
                    // Any other single character: an operator or
                    // punctuation token; none of them move the
                    // balance.
                    self.pos += 1;
                    self.regex_allowed = true;
                    Ok(Xr5Token {
                        token_type: Xr5TokenType::Other,
                        start,
                        end: self.pos,
                    })
                }
            }
        }
    }

    fn skip_whitespace_and_comments(&mut self) {
        while self.pos < self.input.len() {
            let c = self.input[self.pos];
            if c.is_whitespace() {
                self.pos += 1;
                continue;
            }
            if c == '/' && self.pos + 1 < self.input.len() && self.input[self.pos + 1] == '/' {
                self.pos += 2;
                while self.pos < self.input.len() && self.input[self.pos] != '\n' {
                    self.pos += 1;
                }
                continue;
            }
            if c == '/' && self.pos + 1 < self.input.len() && self.input[self.pos + 1] == '*' {
                self.pos += 2;
                while self.pos + 1 < self.input.len()
                    && !(self.input[self.pos] == '*' && self.input[self.pos + 1] == '/')
                {
                    self.pos += 1;
                }
                self.pos = usize::min(self.pos + 2, self.input.len());
                continue;
            }
            return;
        }
    }

    fn scan_string(&mut self, quote: char) {
        self.pos += 1; // opening quote
        while self.pos < self.input.len() {
            let c = self.input[self.pos];
            if c == '\\' {
                self.pos += 2;
                continue;
            }
            self.pos += 1;
            if c == quote {
                return;
            }
        }
    }

    fn scan_regex(&mut self) {
        self.pos += 1; // opening '/'
        let mut in_class = false;
        while self.pos < self.input.len() {
            let c = self.input[self.pos];
            if c == '\\' {
                self.pos += 2;
                continue;
            }
            if c == '[' {
                in_class = true;
            }
            if c == ']' {
                in_class = false;
            }
            self.pos += 1;
            if c == '/' && !in_class {
                while self.pos < self.input.len() && self.input[self.pos].is_alphabetic() {
                    self.pos += 1; // flags
                }
                return;
            }
            if c == '\n' {
                return; // unterminated; bail at the newline
            }
        }
    }
}

const KEYWORDS: [&str; 32] = [
    "break",
    "case",
    "catch",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "finally",
    "for",
    "function",
    "if",
    "in",
    "instanceof",
    "new",
    "return",
    "switch",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "yield",
    "await",
    "let",
    "const",
    "class",
    "extends",
    "of",
];

const OPERAND_KEYWORDS: [&str; 5] = ["this", "true", "false", "null", "super"];

// ---------------------------------------------------------------------------
// o.yf5.a — brace-matched function remainder, VERBATIM (doc 04 §3.3)
// ---------------------------------------------------------------------------

/// Port of `o.yf5.a(js, needle)`, verbatim from the deposited source:
///
///  1. Find `needle` with `indexOf`, SKIPPING occurrences whose
///     preceding character is a letter/digit/`_`/`&`/`.` — the search
///     restarts after such an occurrence
///     (`indexOf(needle, i + needle.length)`). The source's loop
///     condition is `i > 1`, so an occurrence at index 0 or 1 is
///     accepted without the preceding-character check; that quirk is
///     preserved.
///  2. Tokenise the remainder with [`Xr5Tokenizer`]: wait for the
///     first LC token, then return the substring up to the end of
///     the token at which the tokenizer reports brace-balance
///     closure.
///  3. Needle absent → `PlayerJsException("Start not found")`; EOF
///     before closure → `PlayerJsException("Could not find matching
///     braces")`.
pub struct Yf5;

impl Yf5 {
    pub fn extract(js: &str, needle: &str) -> Result<String, PlayerJsException> {
        let js_chars: Vec<char> = js.chars().collect();
        let needle_chars: Vec<char> = needle.chars().collect();
        let mut index = find_from(&js_chars, &needle_chars, 0);
        while let Some(i) = index {
            if i <= 1 {
                break;
            }
            let c = js_chars[i - 1];
            if !c.is_alphanumeric() && c != '_' && c != '&' && c != '.' {
                break;
            }
            index = find_from(&js_chars, &needle_chars, i + needle_chars.len());
        }
        let index = index.ok_or_else(|| PlayerJsException::new("Start not found"))?;
        let rest: String = js_chars[index + needle_chars.len()..].iter().collect();
        let rest_chars: Vec<char> = rest.chars().collect();
        let mut tokenizer = Xr5Tokenizer::new(&rest);
        let mut seen_lc = false;
        loop {
            let token = tokenizer.next_token()?;
            if token.token_type == Xr5TokenType::Lc {
                seen_lc = true;
            } else {
                if seen_lc && tokenizer.is_balanced() {
                    return Ok(rest_chars[..token.end].iter().collect());
                }
                if token.token_type == Xr5TokenType::Eof {
                    return Err(PlayerJsException::new("Could not find matching braces"));
                }
            }
        }
    }
}

/// `indexOf(needle, from)` over char slices: the first occurrence of
/// `needle` at or after `from`, or `None` (Kotlin's `-1`).
fn find_from(haystack: &[char], needle: &[char], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(usize::min(from, haystack.len()));
    }
    if from > haystack.len() || haystack.len() - from < needle.len() {
        return None;
    }
    haystack[from..]
        .windows(needle.len())
        .position(|w| w == needle)
        .map(|rel| from + rel)
}

// ---------------------------------------------------------------------------
// o.oe8 — WebView call-site script builders (doc 04 §3.2)
// ---------------------------------------------------------------------------

/// Port of `o.oe8` (Kotlin object in the source): whole-player-JS
/// transformers that string-replace the player trailer
/// `})(_yt_player);`. `xra.L` is Kotlin's literal `String.replace`,
/// so every trailer occurrence is replaced and a missing trailer
/// leaves the script unchanged — preserved here (`str::replace` has
/// the same replace-all literal semantics).
pub struct Oe8Scripts;

impl Oe8Scripts {
    const TRAILER: &'static str = "})(_yt_player);";

    /// `oe8.a(js, functionName)`: expose a plain function on `window`.
    pub fn plain(js: &str, function_name: &str) -> String {
        js.replace(
            Self::TRAILER,
            &format!("window.{function_name}={function_name};{}", Self::TRAILER),
        )
    }

    /// `oe8.b(js, urlHelperClassName)`: the nsig URL-helper wrapper
    /// (used by `znc`), injecting `window.__n_deobfuscate` exactly as
    /// doc 04 §3.2 quotes it.
    pub fn url_helper(js: &str, url_helper_class_name: &str) -> String {
        js.replace(
            Self::TRAILER,
            &format!(
                "\nwindow.__n_deobfuscate=function(input){{\n  var url='https://www.youtube.com/videoplayback?n='+encodeURIComponent(String(input));\n  var h=new {url_helper_class_name}(url,true);\n  return h.get('n');\n}};{}",
                Self::TRAILER
            ),
        )
    }

    /// `oe8.c(js, functionName)`: the sig URL-helper wrapper.
    pub fn sig_url_helper(js: &str, function_name: &str) -> String {
        js.replace(
            Self::TRAILER,
            &format!(
                "\nwindow.__sig_deobfuscate=function(input){{\n  var h={function_name}('https://www.youtube.com/videoplayback','signature',String(input));\n  return h.get('signature');\n}};{}",
                Self::TRAILER
            ),
        )
    }
}

// ---------------------------------------------------------------------------
// o.zf5 — the standalone-engine facade, as a stage
// ---------------------------------------------------------------------------

/// Port of `o.zf5` (doc 04 §2.3, EXTRACTOR-RE §2.4): a facade over
/// the host's `lu4` JS provider. The recovered provider behaviours
/// (from the deposited sources):
///
///  - `zf5.a(script)` — the COMPILE step: `lu4.a` delegates to
///    `JavaScriptEnvironment.compileOrThrow(script)` when present,
///    else Rhino's `Context.compileString` (compile WITHOUT
///    executing — `o.ag5.c`); on the WebView provider (`o.ymc`) `a()`
///    is a no-op.
///  - `zf5.b(script, name, args…)` — execution: evaluate the script
///    and invoke the named function; a null provider yields `""`.
///
/// Here the provider is the [`JsEngine`] seam: [`Zf5Stage::compile`]
/// maps to [`JsEngine::compile`] (a real `compileString` on the
/// concrete engine; the trait default is the no-op, mirroring the
/// WebView provider's `a()`), and [`Zf5Stage::execute`] maps to
/// [`JsEngine::call_function`]. The two steps are distinct and
/// separately testable, and their failures are classified distinctly:
/// [`Zf5CompileFailure`] vs [`Zf5ExecutionFailure`] (Kotlin:
/// `Zf5Stage.CompileFailure` / `Zf5Stage.ExecutionFailure`).
pub struct Zf5Stage {
    engine: Arc<dyn JsEngine>,
}

/// `zf5.a` failure: the script did not compile (Kotlin
/// `Zf5Stage.CompileFailure`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zf5CompileFailure {
    pub message: String,
    pub cause: Option<JsEngineException>,
}

impl fmt::Display for Zf5CompileFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Zf5CompileFailure {}

/// `zf5.b` failure: the script compiled but execution failed
/// (Kotlin `Zf5Stage.ExecutionFailure`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Zf5ExecutionFailure {
    pub message: String,
    pub cause: Option<JsEngineException>,
}

impl fmt::Display for Zf5ExecutionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for Zf5ExecutionFailure {}

impl Zf5Stage {
    pub fn new(engine: Arc<dyn JsEngine>) -> Self {
        Zf5Stage { engine }
    }

    /// `zf5.a(script)`: compile-check `script` without executing it.
    pub fn compile(&self, script: &str) -> Result<(), Zf5CompileFailure> {
        self.engine.compile(script).map_err(|e| Zf5CompileFailure {
            message: if e.message.is_empty() {
                "JavaScript compile failed".to_string()
            } else {
                e.message.clone()
            },
            cause: Some(e),
        })
    }

    /// `zf5.b(script, name, value)`: execute and invoke `name` with
    /// `value`.
    pub fn execute(
        &self,
        script: &str,
        function_name: &str,
        value: &str,
    ) -> Result<Option<String>, Zf5ExecutionFailure> {
        self.engine
            .call_function(script, function_name, value)
            .map_err(|e| Zf5ExecutionFailure {
                message: if e.message.is_empty() {
                    "JavaScript execution failed".to_string()
                } else {
                    e.message.clone()
                },
                cause: Some(e),
            })
    }
}

// ---------------------------------------------------------------------------
// o.l9d.a — function-source extraction (the template's candidate step)
// ---------------------------------------------------------------------------

/// `l9d.f`'s pattern-stage failure (the source's `RegexParser`
/// exception is not a ParsingException).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct L9dPatternException {
    pub message: String,
}

impl L9dPatternException {
    pub fn new(message: impl Into<String>) -> Self {
        L9dPatternException {
            message: message.into(),
        }
    }
}

impl fmt::Display for L9dPatternException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.message)
    }
}

impl std::error::Error for L9dPatternException {}

/// The unified failure of [`L9dSourceExtraction::extract`] /
/// [`L9dSourceExtraction::extract_fallback`]: the Kotlin code throws
/// either [`L9dPatternException`] (pattern stage) or
/// [`PlayerJsException`] (validation stage) from these entry points;
/// Rust keeps the two distinct as variants rather than collapsing
/// them into one type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum L9dError {
    Pattern(L9dPatternException),
    Player(PlayerJsException),
}

impl fmt::Display for L9dError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            L9dError::Pattern(e) => write!(f, "{}", e.message),
            L9dError::Player(e) => write!(f, "{}", e.message),
        }
    }
}

impl std::error::Error for L9dError {}

impl From<L9dPatternException> for L9dError {
    fn from(e: L9dPatternException) -> Self {
        L9dError::Pattern(e)
    }
}

impl From<PlayerJsException> for L9dError {
    fn from(e: PlayerJsException) -> Self {
        L9dError::Player(e)
    }
}

/// Port of `o.l9d.a(js, name)` from the deposited `o/l9d.java`:
/// `a()` is `e()` with a fallback to `f()` on ANY exception.
///
///  - `e(js, name)`: `needle = name + "=function"`, result is
///    `needle + yf5.a(js, needle) + ";"` — the primary path, on the
///    verbatim [`Yf5`] port.
///  - `f(js, name)`: regex-extract the classic split/join body
///    (`<name>=\s*function([\S\s]*?\}\s*return [\w$]+?\.join\(\"\"\)\s*\};)`,
///    DOTALL; `RegexParser.d` returns group 1), rebuild as
///    `"function " + name + group`, and VALIDATE it through
///    `l9d.g` = `zf5.a(candidate)`, whose failure becomes
///    `PlayerJsException("validateFunction fail", e)`.
pub struct L9dSourceExtraction;

impl L9dSourceExtraction {
    // l9d.f's pattern, verbatim (DOTALL = Java flag 32; the pattern
    // spans lines via the explicit [\S\s] class, so no DOTALL flag
    // is needed in the Rust regex).
    const FALLBACK_PATTERN_TEXT: &'static str =
        r#"=\s*function([\S\s]*?\}\s*return [\w$]+?\.join\(\"\"\)\s*\};)"#;

    /// `l9d.a(js, name)`: [`L9dSourceExtraction::extract_primary`],
    /// falling back to [`L9dSourceExtraction::extract_fallback`].
    pub fn extract(js: &str, name: &str, zf5: &Zf5Stage) -> Result<String, L9dError> {
        match Self::extract_primary(js, name) {
            Ok(source) => Ok(source),
            Err(_) => Self::extract_fallback(js, name, zf5),
        }
    }

    /// `l9d.e(js, name)`.
    pub fn extract_primary(js: &str, name: &str) -> Result<String, PlayerJsException> {
        let needle = format!("{name}=function");
        Ok(format!("{}{};", needle, Yf5::extract(js, &needle)?))
    }

    /// `l9d.f(js, name)` + `l9d.g` validation.
    pub fn extract_fallback(js: &str, name: &str, zf5: &Zf5Stage) -> Result<String, L9dError> {
        let pattern_text = format!("{}{}", regex::escape(name), Self::FALLBACK_PATTERN_TEXT);
        let pattern = Regex::new(&pattern_text).expect("static l9d fallback pattern");
        let group = pattern
            .captures(js)
            .map(|m| m[1].to_string())
            .ok_or_else(|| {
                L9dError::Pattern(L9dPatternException::new(format!(
                    "Failed to find pattern \"{pattern_text}\""
                )))
            })?;
        Ok(Self::validate(&format!("function {name}{group}"), zf5)?)
    }

    /// `l9d.g(candidate)`: `zf5.a` compile validation, wrapped as in
    /// the source. The Kotlin wrapper carries the
    /// [`Zf5CompileFailure`] as its `cause`; [`PlayerJsException`]
    /// has no cause field in this crate (see its doc in
    /// `signature.rs`), so the cause is dropped at this boundary,
    /// exactly as at the other `PlayerJsException` call sites.
    pub fn validate(candidate: &str, zf5: &Zf5Stage) -> Result<String, PlayerJsException> {
        zf5.compile(candidate)
            .map_err(|_| PlayerJsException::new("validateFunction fail"))?;
        Ok(candidate.to_string())
    }
}

// ---------------------------------------------------------------------------
// b.j — URL-helper (g.*) class extraction (the znc fallback)
// ---------------------------------------------------------------------------

/// The `b.j` helper-class pattern text, verbatim.
const HELPER_PATTERN_TEXT: &str = r"new\s+(g\.[a-zA-Z0-9_$]+)\s*\([a-zA-Z0-9_$]+,\s*(?:!0|true)\)";

fn helper_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(HELPER_PATTERN_TEXT).expect("static helper regex"))
}

/// Port of `b.j(js, knownSignature)` (EXTRACTOR-RE §2.4, doc 04
/// §2.3): the `g.*` helper class name for a URL_HELPER signature.
///
///  - A null `knownSignature` is resolved via `b.g`
///    ([`SigFunctionLocator`]); any failure there yields null (the
///    source catches and returns null) — `Ok(None)` here.
///  - A non-URL_HELPER signature yields null (`b.k` check).
///  - Otherwise the helper class is regex-extracted from the
///    function body —
///    `new\s+(g\.[A-Za-z0-9_$]+)\s*\(<ident>,\s*(?:!0|true)\)` —
///    where the body is `yf5.a(js, "<name>=function")` (the verbatim
///    [`Yf5`] port). `yf5` / pattern failures propagate, as in the
///    source (`RegexParser.c` throws on no match).
pub struct UrlHelperClassExtractor;

impl UrlHelperClassExtractor {
    pub fn extract(
        js: &str,
        known_signature: Option<&JsFuncSignature>,
    ) -> Result<Option<String>, PlayerJsException> {
        let located;
        let sig: &JsFuncSignature = match known_signature {
            Some(sig) => sig,
            None => match SigFunctionLocator::locate(js) {
                Ok(sig) => {
                    located = sig;
                    &located
                }
                Err(_) => return Ok(None),
            },
        };
        if !SigFunctionLocator::is_url_helper(sig) {
            return Ok(None);
        }
        let needle = format!("{}=function", sig.func_name);
        let body = Yf5::extract(js, &needle)?;
        let haystack = format!("{needle}{body}");
        helper_pattern()
            .captures(&haystack)
            .map(|m| Some(m[1].to_string()))
            .ok_or_else(|| {
                PlayerJsException::new(format!("Failed to find pattern \"{HELPER_PATTERN_TEXT}\""))
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::js_engine::JsValue;
    use crate::signature::SigArg;

    // ------------------------------------------------------------------
    // Fake engine standing in for Rhino in the Kotlin tests.
    //
    // The Kotlin stage tests run against the real RhinoJsEngine:
    // `compile` really parses (an unbalanced function body fails) and
    // `call_function` really invokes (a missing function fails). This
    // fake reproduces exactly those two behaviours for the shapes the
    // translated tests use: compile fails iff braces/parens are
    // unbalanced (naive scan — the test scripts carry no braces in
    // strings), and call_function fails unless the script defines
    // `function <name>` / `<name>=function` / `<name> = function`,
    // in which case it returns its argument unchanged (the identity
    // functions the tests define).
    // ------------------------------------------------------------------

    struct FakeStageEngine;

    impl JsEngine for FakeStageEngine {
        fn evaluate(&self, _script: &str) -> Result<Option<JsValue>, JsEngineException> {
            Ok(None)
        }

        fn compile(&self, script: &str) -> Result<(), JsEngineException> {
            let mut braces: i32 = 0;
            let mut parens: i32 = 0;
            for c in script.chars() {
                match c {
                    '{' => braces += 1,
                    '}' => braces -= 1,
                    '(' => parens += 1,
                    ')' => parens -= 1,
                    _ => {}
                }
                if braces < 0 || parens < 0 {
                    return Err(JsEngineException::new("unbalanced script"));
                }
            }
            if braces != 0 || parens != 0 {
                return Err(JsEngineException::new("unbalanced script"));
            }
            Ok(())
        }

        fn call_function(
            &self,
            script: &str,
            function_name: &str,
            arg: &str,
        ) -> Result<Option<String>, JsEngineException> {
            let defined = script.contains(&format!("function {function_name}"))
                || script.contains(&format!("{function_name}=function"))
                || script.contains(&format!("{function_name} = function"));
            if !defined {
                return Err(JsEngineException::new(format!(
                    "JS function not found: {function_name}"
                )));
            }
            Ok(Some(arg.to_string()))
        }
    }

    fn zf5_fake() -> Zf5Stage {
        Zf5Stage::new(Arc::new(FakeStageEngine))
    }

    // ------------------------------------------------------------------
    // oe8 — exact wrapper shapes
    // ------------------------------------------------------------------

    const TRAILER_JS: &str = "CODE})(_yt_player);";

    #[test]
    fn oe8_plain_wrapper_exposes_function_before_trailer() {
        assert_eq!(
            "CODEwindow.NF=NF;})(_yt_player);",
            Oe8Scripts::plain(TRAILER_JS, "NF")
        );
    }

    #[test]
    fn oe8_url_helper_wrapper_injects_n_deobfuscate_exactly() {
        let expected = "CODE\nwindow.__n_deobfuscate=function(input){\n  var url='https://www.youtube.com/videoplayback?n='+encodeURIComponent(String(input));\n  var h=new g.Wx(url,true);\n  return h.get('n');\n};})(_yt_player);";
        assert_eq!(expected, Oe8Scripts::url_helper(TRAILER_JS, "g.Wx"));
    }

    #[test]
    fn oe8_sig_url_helper_wrapper_injects_sig_deobfuscate_exactly() {
        let expected = "CODE\nwindow.__sig_deobfuscate=function(input){\n  var h=SF('https://www.youtube.com/videoplayback','signature',String(input));\n  return h.get('signature');\n};})(_yt_player);";
        assert_eq!(expected, Oe8Scripts::sig_url_helper(TRAILER_JS, "SF"));
    }

    #[test]
    fn oe8_without_trailer_leaves_script_unchanged() {
        let js = "var x=1;";
        assert_eq!(js, Oe8Scripts::plain(js, "NF"));
        assert_eq!(js, Oe8Scripts::url_helper(js, "g.Wx"));
    }

    // ------------------------------------------------------------------
    // yf5.a — verbatim needle skipping + brace balance via xr5
    // ------------------------------------------------------------------

    #[test]
    fn yf5_skips_occurrence_preceded_by_letter() {
        // The first "NF=function" (index 3) is preceded by 'x' (a
        // letter) and is skipped; the real definition follows.
        let js = r#"zzxNF=function(a){return 1}; NF=function(a){return a+"}"}"#;
        assert_eq!(
            r#"(a){return a+"}"}"#,
            Yf5::extract(js, "NF=function").unwrap()
        );
    }

    #[test]
    fn yf5_skips_occurrences_preceded_by_dot_ampersand_underscore_digit() {
        for prefix in [".", "&", "_", "9"] {
            let js = format!("a{prefix}NF=function(a){{bad}} NF=function(a){{good}}");
            assert_eq!(
                "(a){good}",
                Yf5::extract(&js, "NF=function").unwrap(),
                "prefix {prefix}"
            );
        }
    }

    #[test]
    fn yf5_needle_absent_throws_start_not_found() {
        let e = Yf5::extract("var x=1;", "NF=function").unwrap_err();
        assert_eq!("Start not found", e.message);
    }

    #[test]
    fn yf5_unbalanced_braces_throw_matching_braces() {
        let e = Yf5::extract("NF=function(a){return a;", "NF=function").unwrap_err();
        assert_eq!("Could not find matching braces", e.message);
    }

    #[test]
    fn yf5_braces_inside_strings_regex_and_comments_do_not_count() {
        let js = r#"NF=function(a){var s="{";var r=/\}/;/* } */return a}"#;
        assert_eq!(
            r#"(a){var s="{";var r=/\}/;/* } */return a}"#,
            Yf5::extract(js, "NF=function").unwrap()
        );
    }

    #[test]
    fn xr5_unmatched_closing_brace_message() {
        let mut tokenizer = Xr5Tokenizer::new("}");
        let e = tokenizer.next_token().unwrap_err();
        assert_eq!("unmatched closing brace at 0", e.message);
    }

    #[test]
    fn xr5_unmatched_closing_paren_message_keeps_source_typo() {
        let mut tokenizer = Xr5Tokenizer::new(")");
        let e = tokenizer.next_token().unwrap_err();
        assert_eq!("unmached closing paren at 0", e.message);
    }

    // ------------------------------------------------------------------
    // l9d.a — primary (yf5) path, fallback (validate) path
    // ------------------------------------------------------------------

    #[test]
    fn l9d_primary_extracts_via_yf5() {
        let js = r#"var NF=function(a){return a.split("").reverse().join("")};"#;
        assert_eq!(
            r#"NF=function(a){return a.split("").reverse().join("")};"#,
            L9dSourceExtraction::extract(js, "NF", &zf5_fake()).unwrap()
        );
    }

    #[test]
    fn l9d_fallback_builds_validated_function() {
        // No "NF=function" needle ("NF= function" defeats e()), but
        // the classic split/join body (inner block, then
        // `return b.join("")}`) matches f()'s pattern; the rebuilt
        // candidate is compile-validated via l9d.g/zf5.a.
        let js = r#"NF= function(a){b=a.split("");if(b){b=b}return b.join("")};"#;
        assert_eq!(
            r#"function NF(a){b=a.split("");if(b){b=b}return b.join("")};"#,
            L9dSourceExtraction::extract(js, "NF", &zf5_fake()).unwrap()
        );
    }

    #[test]
    fn l9d_fallback_no_match_throws_pattern_exception() {
        let e = L9dSourceExtraction::extract_fallback("var x=1;", "NF", &zf5_fake()).unwrap_err();
        assert!(
            matches!(e, L9dError::Pattern(_)),
            "expected L9dError::Pattern, got {e:?}"
        );
    }

    #[test]
    fn l9d_validate_wraps_compile_failure() {
        let e = L9dSourceExtraction::validate("function NF(a){", &zf5_fake()).unwrap_err();
        assert_eq!("validateFunction fail", e.message);
        // The Kotlin test also asserts the cause is a
        // Zf5Stage.CompileFailure; PlayerJsException carries no cause
        // in this crate (see L9dSourceExtraction::validate's doc), so
        // the cause half is not reproducible here — the compile
        // failure itself is asserted directly in the zf5 test below.
    }

    // ------------------------------------------------------------------
    // b.j — URL-helper class extraction
    // ------------------------------------------------------------------

    const URL_HELPER_JS: &str =
        r#"var AB=function(a,b,c){var d=new g.Wx(a,true);d.set("alr","yes");return d};"#;

    #[test]
    fn url_helper_class_extracted_from_known_signature() {
        let sig = JsFuncSignature {
            func_name: "AB".to_string(),
            args: vec![SigArg::UrlHelper],
        };
        assert_eq!(
            Some("g.Wx".to_string()),
            UrlHelperClassExtractor::extract(URL_HELPER_JS, Some(&sig)).unwrap()
        );
    }

    #[test]
    fn url_helper_class_resolved_via_locator_when_signature_unknown() {
        assert_eq!(
            Some("g.Wx".to_string()),
            UrlHelperClassExtractor::extract(URL_HELPER_JS, None).unwrap()
        );
    }

    #[test]
    fn url_helper_class_null_for_non_helper_signature() {
        let sig = JsFuncSignature {
            func_name: "AB".to_string(),
            args: vec![SigArg::Input],
        };
        assert_eq!(
            None,
            UrlHelperClassExtractor::extract(URL_HELPER_JS, Some(&sig)).unwrap()
        );
    }

    // ------------------------------------------------------------------
    // zf5 stage — compile classified distinctly from execution
    // ------------------------------------------------------------------

    #[test]
    fn zf5_compile_failure_is_distinct_from_execution_failure() {
        let zf5 = zf5_fake();
        assert!(zf5.compile("function broken(a){").is_err());
        let compile_err = zf5.compile("function broken(a){").unwrap_err();
        assert!(compile_err.cause.is_some());

        let exec_err = zf5.execute("var x=1;", "missingFn", "v").unwrap_err();
        assert!(exec_err.cause.is_some());

        // And a clean compile + execute round-trip.
        zf5.compile("function ok(a){return a}").unwrap();
        assert_eq!(
            Some("v".to_string()),
            zf5.execute("function ok(a){return a}", "ok", "v").unwrap()
        );
    }
}
