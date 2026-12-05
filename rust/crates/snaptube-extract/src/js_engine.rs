//! Standalone JavaScript execution seam — port of Kotlin
//! `extractor/JsEngine.kt` (EXTRACTOR-RE.md §2.4).
//!
//! The original executes extracted player functions through the obfuscated
//! bridge `o.zf5` (`zf5.b(script, functionName, arg)` evaluates a whole
//! script string and invokes a named function with one string argument;
//! `zf5.a(script)` is its compile step). `zf5` was recovered in RE phase 1
//! (doc 04) as a facade over the host `lu4` provider; the facade itself is
//! ported as the `zf5` decipher stage over this seam, and [`JsEngine::compile`]
//! below is the provider-side compile primitive `zf5.a` delegates to.
//! Keeping it a trait means the engine is swappable without touching the
//! decipher pipeline: the desktop implementation is Boa
//! (`snaptube_engine::extract_js::BoaJsEngine`, Wave R3 — the Kotlin
//! desktop engine was Rhino behind this same seam; Rhino itself is not
//! ported), and the WebView leg stays a host seam.
//!
//! Honesty limit (carried from the Kotlin engine's notes): a JS engine's
//! language level may reject or mis-run some modern player syntax.
//! Failures surface as [`JsEngineException`] and the decipher layer
//! converts them to ERR_PLAYER_JS / ERR_DECIPHER so extraction degrades
//! to the yt-dlp fallback — a wrong signature is never silently produced.

use std::fmt;

/// Mirror of Kotlin's `JsEngineException`: the single failure type of the
/// JS seam. The decipher layer maps it to ERR_PLAYER_JS / ERR_DECIPHER.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JsEngineException {
    pub message: String,
}

impl JsEngineException {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for JsEngineException {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for JsEngineException {}

/// The Rust shape of Kotlin's `Any?` evaluate result: the value classes a
/// player script can meaningfully hand back to the decipher pipeline.
/// Engines collapse `undefined` and `null` to `None` at the trait
/// boundary (Kotlin's `evaluate` returns null for either); any other JS
/// value without a direct counterpart is stringified by the engine into
/// [`JsValue::Str`], matching Rhino's `Context.toString` behaviour.
#[derive(Debug, Clone, PartialEq)]
pub enum JsValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
}

/// Standalone JavaScript execution seam (Kotlin `JsEngine`).
pub trait JsEngine: Send + Sync {
    /// Evaluate `script` in a fresh scope; returns the script's result
    /// value, or `None` when it is undefined/null.
    fn evaluate(&self, script: &str) -> Result<Option<JsValue>, JsEngineException>;

    /// Compile-check `script` WITHOUT executing it — the `zf5.a` step
    /// (Wave K8.2): the recovered standalone provider (`o.ag5`) maps it
    /// to a real parse/compile primitive, while the WebView provider's
    /// (`o.ymc`) `a()` is a no-op. The default here is therefore the
    /// no-op; engines with a real compile primitive override it.
    ///
    /// # Errors
    /// Returns [`JsEngineException`] when compilation fails.
    fn compile(&self, script: &str) -> Result<(), JsEngineException> {
        let _ = script;
        Ok(())
    }

    /// Evaluate `script`, then call the named top-level function with
    /// `arg` as its single string argument. Returns the result via JS
    /// string conversion, or `None` when the function returns
    /// undefined/null.
    fn call_function(
        &self,
        script: &str,
        function_name: &str,
        arg: &str,
    ) -> Result<Option<String>, JsEngineException>;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small scripted fake engine: `evaluate` echoes a fixed number,
    /// `call_function` records nothing and returns the arg uppercased.
    /// It deliberately does NOT override `compile`, exercising the trait
    /// default (the `zf5.a` WebView-provider no-op behaviour).
    struct FakeEngine;

    impl JsEngine for FakeEngine {
        fn evaluate(&self, _script: &str) -> Result<Option<JsValue>, JsEngineException> {
            Ok(Some(JsValue::Number(42.0)))
        }

        fn call_function(
            &self,
            _script: &str,
            _function_name: &str,
            arg: &str,
        ) -> Result<Option<String>, JsEngineException> {
            Ok(Some(arg.to_uppercase()))
        }
    }

    #[test]
    fn default_compile_is_ok() {
        let engine = FakeEngine;
        assert_eq!(engine.compile("this is (((not valid js"), Ok(()));
    }

    #[test]
    fn fake_engine_evaluate_and_call_function() {
        let engine = FakeEngine;
        assert_eq!(engine.evaluate("anything"), Ok(Some(JsValue::Number(42.0))));
        assert_eq!(
            engine.call_function("s", "f", "abc"),
            Ok(Some("ABC".to_string()))
        );
    }

    #[test]
    fn exception_display_is_the_message() {
        let err = JsEngineException::new("JS function not found: f");
        assert_eq!(err.to_string(), "JS function not found: f");
        assert_eq!(err.message, "JS function not found: f");
        // Usable through the standard error trait object, like Kotlin's
        // Exception role in the decipher layer's error mapping.
        let boxed: Box<dyn std::error::Error> = Box::new(err);
        assert_eq!(boxed.to_string(), "JS function not found: f");
    }
}
