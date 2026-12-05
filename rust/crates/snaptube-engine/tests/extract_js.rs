//! Integration tests for the Boa-backed JS engine seam (Wave R3):
//! `BoaJsEngine` against the real Boa interpreter, mirroring the
//! behaviours Kotlin's `RhinoJsEngine` guarantees the decipher layer —
//! fresh scope per call, undefined/null → None, JS string conversion of
//! `call_function` results, and the exact "JS function not found"
//! message.

use snaptube_engine::extract_js::BoaJsEngine;
use snaptube_extract::js_engine::{JsEngine, JsValue};

#[test]
fn evaluate_arithmetic() {
    let engine = BoaJsEngine::new();
    assert_eq!(engine.evaluate("1 + 2"), Ok(Some(JsValue::Number(3.0))));
    assert_eq!(
        engine.evaluate("6 * 7"),
        Ok(Some(JsValue::Number(42.0)))
    );
}

#[test]
fn evaluate_string_and_bool() {
    let engine = BoaJsEngine::new();
    assert_eq!(
        engine.evaluate("'snaptube'"),
        Ok(Some(JsValue::Str("snaptube".to_string())))
    );
    assert_eq!(
        engine.evaluate("'a' + 'b'"),
        Ok(Some(JsValue::Str("ab".to_string())))
    );
    assert_eq!(engine.evaluate("1 < 2"), Ok(Some(JsValue::Bool(true))));
}

#[test]
fn evaluate_undefined_and_null_are_none() {
    let engine = BoaJsEngine::new();
    assert_eq!(engine.evaluate("undefined"), Ok(None));
    assert_eq!(engine.evaluate("null"), Ok(None));
    assert_eq!(engine.evaluate("var x = 1;"), Ok(None));
}

#[test]
fn evaluate_object_falls_back_to_js_string_conversion() {
    let engine = BoaJsEngine::new();
    assert_eq!(
        engine.evaluate("({})"),
        Ok(Some(JsValue::Str("[object Object]".to_string())))
    );
}

#[test]
fn evaluate_syntax_error_is_exception() {
    let engine = BoaJsEngine::new();
    let err = engine.evaluate("1 +").unwrap_err();
    assert!(!err.message.is_empty());
}

#[test]
fn call_function_reverses_string() {
    let engine = BoaJsEngine::new();
    let script = "function f(a) { return a.split(\"\").reverse().join(\"\"); }";
    assert_eq!(
        engine.call_function(script, "f", "abcde"),
        Ok(Some("edcba".to_string()))
    );
}

#[test]
fn call_function_result_uses_js_string_conversion() {
    let engine = BoaJsEngine::new();
    let script = "function g(a) { return a.length; }";
    assert_eq!(
        engine.call_function(script, "g", "abcd"),
        Ok(Some("4".to_string()))
    );
}

#[test]
fn call_function_undefined_result_is_none() {
    let engine = BoaJsEngine::new();
    let script = "function h(a) { }";
    assert_eq!(engine.call_function(script, "h", "x"), Ok(None));
}

#[test]
fn call_function_missing_function_has_kotlin_exact_message() {
    let engine = BoaJsEngine::new();
    let err = engine
        .call_function("var x = 1;", "nope", "x")
        .unwrap_err();
    assert_eq!(err.message, "JS function not found: nope");
    assert_eq!(err.to_string(), "JS function not found: nope");
}

#[test]
fn compile_valid_script_is_ok() {
    let engine = BoaJsEngine::new();
    assert_eq!(engine.compile("function f(a) { return a; }"), Ok(()));
    assert_eq!(engine.compile("1 + 2"), Ok(()));
}

#[test]
fn compile_syntax_error_is_err() {
    let engine = BoaJsEngine::new();
    assert!(engine.compile("function f( {").is_err());
    assert!(engine.compile("1 +").is_err());
}

#[test]
fn compile_does_not_execute() {
    // If compile executed the script, this would still be Ok (no throw
    // is observable through the seam) — the real check is that a script
    // whose *execution* throws still compiles: parse-only must not run
    // the top-level `throw`.
    let engine = BoaJsEngine::new();
    assert_eq!(engine.compile("throw new Error('boom');"), Ok(()));
}

#[test]
fn state_does_not_leak_between_calls() {
    let engine = BoaJsEngine::new();
    assert_eq!(
        engine.evaluate("var leaked = 123; leaked"),
        Ok(Some(JsValue::Number(123.0)))
    );
    // Fresh scope per call: `leaked` from the previous evaluate is not
    // visible in the next one.
    assert_eq!(
        engine.evaluate("typeof leaked"),
        Ok(Some(JsValue::Str("undefined".to_string())))
    );
}
