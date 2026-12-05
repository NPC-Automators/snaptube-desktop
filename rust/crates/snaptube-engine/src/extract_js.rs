//! Boa-backed [`JsEngine`] — the Rust counterpart of Kotlin's
//! `RhinoJsEngine` (Wave R3; CONTRACT "Extractor Port Program" decision
//! 3: the desktop JS engine behind the seam is Boa, pure Rust — Rhino
//! itself is not ported).
//!
//! Semantics mirror `RhinoJsEngine`:
//! - Every call runs in a FRESH scope. Rhino entered/exited its own
//!   `Context` per call under a lock (Rhino contexts are
//!   thread-confined); the Boa equivalent is building a new
//!   [`boa_engine::Context`] per call, which also guarantees no state
//!   leaks between calls. A fresh context per call makes the engine
//!   trivially `Send + Sync` with no locking.
//! - `evaluate` returns null for undefined/null results, like Rhino's
//!   `Undefined.instance` check.
//! - `call_function` throws `JS function not found: <name>` when the
//!   named top-level function is absent — Kotlin's exact message.
//! - `compile` is the `zf5.a` step: a parse-only check. It uses Boa's
//!   [`boa_engine::Script::parse`], which parses the script into its
//!   compiled form WITHOUT evaluating it, so no side effects run.
//!
//! Honesty limit (from the Kotlin engine's notes): Boa's language level
//! may reject or mis-run some modern player syntax. Failures surface as
//! [`JsEngineException`] and the decipher layer converts them to
//! ERR_PLAYER_JS / ERR_DECIPHER so extraction degrades to the yt-dlp
//! fallback — a wrong signature is never silently produced.

use boa_engine::{Context, JsString, JsValue as BoaValue, Script, Source};
use snaptube_extract::js_engine::{JsEngine, JsEngineException, JsValue};

/// Boa implementation of the extractor's [`JsEngine`] seam.
#[derive(Debug, Default)]
pub struct BoaJsEngine;

impl BoaJsEngine {
    pub fn new() -> Self {
        Self
    }
}

/// Map any Boa error to the seam's single failure type, keeping the
/// error's message (Kotlin: `JsEngineException(e.message ?: "JavaScript
/// execution failed", e)`).
fn to_exception<E: std::fmt::Display>(err: E) -> JsEngineException {
    let message = err.to_string();
    if message.is_empty() {
        JsEngineException::new("JavaScript execution failed")
    } else {
        JsEngineException::new(message)
    }
}

/// JS string conversion of a value (`Context.toString(result)` in the
/// Kotlin engine): `value.toString()` semantics via Boa's `to_string`.
fn js_string_conversion(
    context: &mut Context,
    value: &BoaValue,
) -> Result<String, JsEngineException> {
    let string = value.to_string(context).map_err(to_exception)?;
    Ok(string.to_std_string_lossy())
}

/// Map a Boa result value to the seam's [`JsValue`] shape: undefined and
/// null collapse to `None`; bool/number/string map directly; anything
/// else falls back to its JS string conversion as [`JsValue::Str`].
fn map_value(
    context: &mut Context,
    value: &BoaValue,
) -> Result<Option<JsValue>, JsEngineException> {
    if value.is_undefined() || value.is_null() {
        Ok(None)
    } else if let Some(b) = value.as_boolean() {
        Ok(Some(JsValue::Bool(b)))
    } else if let Some(n) = value.as_number() {
        Ok(Some(JsValue::Number(n)))
    } else if let Some(s) = value.as_string() {
        Ok(Some(JsValue::Str(s.to_std_string_lossy())))
    } else {
        Ok(Some(JsValue::Str(js_string_conversion(context, value)?)))
    }
}

impl JsEngine for BoaJsEngine {
    fn evaluate(&self, script: &str) -> Result<Option<JsValue>, JsEngineException> {
        let mut context = Context::default();
        let value = context
            .eval(Source::from_bytes(script))
            .map_err(to_exception)?;
        map_value(&mut context, &value)
    }

    fn compile(&self, script: &str) -> Result<(), JsEngineException> {
        // Parse-only (`zf5.a`): `Script::parse` builds the compiled form
        // and discards it; the script is never evaluated, so nothing in
        // it executes.
        let mut context = Context::default();
        Script::parse(Source::from_bytes(script), None, &mut context).map_err(to_exception)?;
        Ok(())
    }

    fn call_function(
        &self,
        script: &str,
        function_name: &str,
        arg: &str,
    ) -> Result<Option<String>, JsEngineException> {
        let mut context = Context::default();
        context
            .eval(Source::from_bytes(script))
            .map_err(to_exception)?;
        let global = context.global_object();
        let found = global
            .get(JsString::from(function_name), &mut context)
            .map_err(to_exception)?;
        let function = found
            .as_object()
            .and_then(|object| object.as_function())
            .ok_or_else(|| {
                JsEngineException::new(format!("JS function not found: {function_name}"))
            })?;
        let this = BoaValue::from(global);
        let arg_value = BoaValue::from(JsString::from(arg));
        let result = function
            .call(&this, &[arg_value], &mut context)
            .map_err(to_exception)?;
        if result.is_undefined() || result.is_null() {
            Ok(None)
        } else {
            Ok(Some(js_string_conversion(&mut context, &result)?))
        }
    }
}
