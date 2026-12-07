//! Parsers ported from the recovered `o.xf5` helpers of the BotGuard PO
//! token provider (Kotlin `PoTokenProviders.kt`, Wave K5-A audit of
//! `o/xf5.java`).
//!
//! The BotGuard Create and GenerateIT replies are not plain JSON objects:
//! they pass through the `xf5` transforms before anything else may use
//! them. `xf5.c` is a base64 decode over a variant alphabet, `xf5.d`/`xf5.f`
//! render decoded bytes as a JS `Uint8Array` literal, `xf5.e` descrambles
//! a challenge string, `xf5.i` parses the GenerateIT reply and `xf5.h`
//! rebuilds the Create reply as a JSON object string. Every failure is a
//! plain `None` — the Kotlin originals run inside `runCatching` /
//! null-returning helpers, and callers treat an untransformable body as a
//! generator build failure, never as data to hand on raw.

use serde_json::Value;

/// `xf5.c`: base64 decode after the `-`→`+`, `_`→`/`, `.`→`=`
/// substitutions. Kotlin used `java.util.Base64` inside `runCatching`, so
/// any malformed input is `None`.
///
/// The extract crate has no base64 dependency, so the decode is
/// hand-written below: optional `=` padding is accepted (padded and
/// unpadded forms both decode, as with the Java decoder), any other
/// invalid character or shape is rejected.
pub fn decode_base64_variant(value: &str) -> Option<Vec<u8>> {
    let standard: String = value
        .chars()
        .map(|c| match c {
            '-' => '+',
            '_' => '/',
            '.' => '=',
            c => c,
        })
        .collect();
    decode_standard_base64(standard.as_bytes())
}

/// The 6-bit value of a standard-alphabet base64 byte, or `None` for any
/// byte outside the alphabet.
fn base64_value(byte: u8) -> Option<u32> {
    match byte {
        b'A'..=b'Z' => Some(u32::from(byte - b'A')),
        b'a'..=b'z' => Some(u32::from(byte - b'a') + 26),
        b'0'..=b'9' => Some(u32::from(byte - b'0') + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Strict-ish standard base64 decode: trailing `=` padding (at most two)
/// must agree with the unpadded length, a lone trailing character (length
/// ≡ 1 mod 4) is invalid, and every data byte must be in the alphabet.
fn decode_standard_base64(input: &[u8]) -> Option<Vec<u8>> {
    let padding = input.iter().rev().take_while(|&&b| b == b'=').count();
    if padding > 2 {
        return None;
    }
    let body = &input[..input.len() - padding];
    if body.contains(&b'=') {
        return None;
    }
    let remainder = body.len() % 4;
    // Canonical shapes only: a full final group takes no padding, a
    // 2-char final group takes `==`, a 3-char final group takes `=`;
    // the padding may also be omitted entirely.
    let shape_ok = matches!(
        (remainder, padding),
        (0, 0) | (2, 0) | (2, 2) | (3, 0) | (3, 1)
    );
    if !shape_ok {
        return None;
    }

    let mut out = Vec::with_capacity(body.len() / 4 * 3 + 3);
    let mut groups = body.chunks_exact(4);
    for group in &mut groups {
        let n = (base64_value(group[0])? << 18)
            | (base64_value(group[1])? << 12)
            | (base64_value(group[2])? << 6)
            | base64_value(group[3])?;
        out.push((n >> 16) as u8);
        out.push((n >> 8) as u8);
        out.push(n as u8);
    }
    let tail = groups.remainder();
    match tail.len() {
        0 => {}
        2 => {
            let n = (base64_value(tail[0])? << 18) | (base64_value(tail[1])? << 12);
            out.push((n >> 16) as u8);
        }
        3 => {
            let n = (base64_value(tail[0])? << 18)
                | (base64_value(tail[1])? << 12)
                | (base64_value(tail[2])? << 6);
            out.push((n >> 16) as u8);
            out.push((n >> 8) as u8);
        }
        _ => return None,
    }
    Some(out)
}

/// `xf5.d`/`xf5.f`: render decoded bytes as `new Uint8Array([n,n,...])`
/// over the bytes' unsigned values.
pub fn render_uint8_array_literal(encoded: &str) -> Option<String> {
    let bytes = decode_base64_variant(encoded)?;
    let mut out = String::from("new Uint8Array([");
    for (index, byte) in bytes.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&byte.to_string());
    }
    out.push_str("])");
    Some(out)
}

/// `xf5.e`: base64-variant decode, then every byte shifted by +97 (with
/// Kotlin `Byte` truncation, i.e. wrapping), read as UTF-8. Malformed
/// UTF-8 sequences are replaced, matching Kotlin's
/// `String(bytes, Charsets.UTF_8)`.
pub fn descramble_challenge_string(encoded: &str) -> Option<String> {
    let bytes = decode_base64_variant(encoded)?;
    let shifted: Vec<u8> = bytes.iter().map(|b| b.wrapping_add(97)).collect();
    Some(String::from_utf8_lossy(&shifted).into_owned())
}

/// The GenerateIT reply parser, ported from the recovered `o.xf5.i`: the
/// reply is a JSON **array** whose element 0 is a base64-variant string
/// and element 1 is the expiry (seconds, read as a long). Element 0 is
/// decoded by `xf5.c` and rendered by `xf5.f`/`xf5.d` as the JS literal
/// `new Uint8Array([n,n,...])` — that literal is what the WebView stores
/// as `this.integrityToken`. There is no object form: the earlier
/// `{"integrityToken": …}` acceptance was invented and has been removed
/// (K5 audit correction); anything that is not this array shape is `None`.
pub fn parse_generate_it_response(body: &str) -> Option<(String, i64)> {
    let element: Value = serde_json::from_str(body).ok()?;
    let array = element.as_array()?;
    let encoded = array.first()?.as_str()?;
    let expiry = array.get(1)?.as_i64()?;
    let token_literal = render_uint8_array_literal(encoded)?;
    Some((token_literal, expiry))
}

/// The Create-response parser, ported from the recovered `o.xf5.h`.
/// Positional array semantics, exactly as in `xf5.h`: the raw body is a
/// JSON array; when it has more than one element and element 1 is a
/// string, that string is descrambled by `xf5.e` (base64-variant decode
/// via `xf5.c`, then every byte shifted by +97) and parsed as the
/// challenge array; otherwise element 0 is the challenge array. From the
/// challenge array:
///  - `[0]` string → `messageId`
///  - `[1]` array → its first string element →
///    `interpreterJavascript.privateDoNotAccessOrElseSafeScriptWrappedValue`
///  - `[2]` array → its first string element →
///    `interpreterJavascript.privateDoNotAccessOrElseTrustedResourceUrlWrappedValue`
///  - `[3]` string → `interpreterHash`
///  - `[4]` string → `program`
///  - `[5]` string → `globalName`
///  - `[7]` string → `clientExperimentsStateBlob`
///
/// Returns the rebuilt challenge as a JSON object string (the shape
/// `xf5.h` serialises), or `None` when the body does not carry the
/// positional fields.
pub fn parse_create_response(body: &str) -> Option<String> {
    let outer: Value = serde_json::from_str(body).ok()?;
    let outer = outer.as_array()?;
    let second = outer.get(1);
    let inner_owned: Value;
    let inner: &Vec<Value> = if outer.len() > 1 {
        match second.and_then(Value::as_str) {
            Some(scrambled) => {
                let decoded = descramble_challenge_string(scrambled)?;
                inner_owned = serde_json::from_str(&decoded).ok()?;
                inner_owned.as_array()?
            }
            None => outer.first()?.as_array()?,
        }
    } else {
        outer.first()?.as_array()?
    };

    let message_id = string_at(inner, 0)?;
    let safe_script = first_string_in_array_at(inner, 1);
    let trusted_url = first_string_in_array_at(inner, 2);
    let interpreter_hash = string_at(inner, 3)?;
    let program = string_at(inner, 4)?;
    let global_name = string_at(inner, 5)?;
    let client_experiments_state_blob = string_at(inner, 7)?;

    // Built by hand in the Kotlin `buildJsonObject` insertion order: this
    // workspace's serde_json does not enable `preserve_order`, so a map
    // would serialise alphabetically instead.
    Some(format!(
        "{{\"messageId\":{},\"interpreterJavascript\":{{\"privateDoNotAccessOrElseSafeScriptWrappedValue\":{},\"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue\":{}}},\"interpreterHash\":{},\"program\":{},\"globalName\":{},\"clientExperimentsStateBlob\":{}}}",
        quoted(message_id),
        quoted_or_null(safe_script),
        quoted_or_null(trusted_url),
        quoted(interpreter_hash),
        quoted(program),
        quoted(global_name),
        quoted(client_experiments_state_blob),
    ))
}

/// The string element at `index` of the challenge array, if it is one.
fn string_at(array: &[Value], index: usize) -> Option<&str> {
    array.get(index)?.as_str()
}

/// The first string element of the array at `index` of the challenge
/// array, if there is one.
fn first_string_in_array_at(array: &[Value], index: usize) -> Option<&str> {
    let nested = array.get(index)?.as_array()?;
    nested.iter().find_map(Value::as_str)
}

/// A JSON string literal for `value`, escaped by serde_json.
fn quoted(value: &str) -> String {
    serde_json::to_string(value).unwrap_or_else(|_| String::from("\"\""))
}

/// A JSON string literal for `value`, or the JSON `null` literal when the
/// optional wrapped value is absent (Kotlin puts `JsonNull` there).
fn quoted_or_null(value: Option<&str>) -> String {
    value.map(quoted).unwrap_or_else(|| String::from("null"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Standard base64 encoder (test-only), used to build fixtures and to
    /// reverse the `xf5` transforms.
    fn encode_standard_base64(bytes: &[u8]) -> String {
        const ALPHABET: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::new();
        for chunk in bytes.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
            let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
            let n = (b0 << 16) | (b1 << 8) | b2;
            out.push(ALPHABET[((n >> 18) & 63) as usize] as char);
            out.push(ALPHABET[((n >> 12) & 63) as usize] as char);
            if chunk.len() > 1 {
                out.push(ALPHABET[((n >> 6) & 63) as usize] as char);
            } else {
                out.push('=');
            }
            if chunk.len() > 2 {
                out.push(ALPHABET[(n & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
        out
    }

    /// Encode with the `xf5.c` variant substitutions applied.
    fn encode_base64_variant(bytes: &[u8]) -> String {
        encode_standard_base64(bytes)
            .replace('+', "-")
            .replace('/', "_")
            .replace('=', ".")
    }

    /// Reverse `xf5.e`: shift every byte by -97, then variant-encode.
    fn scramble(plain: &str) -> String {
        let shifted: Vec<u8> = plain.bytes().map(|b| b.wrapping_sub(97)).collect();
        encode_base64_variant(&shifted)
    }

    const CHALLENGE_ARRAY_JSON: &str =
        r#"["msg-id", ["safe-script"], ["trusted-url"], "hash-1", "prog-1", "global-1", "ignored", "blob-1"]"#;
    const CHALLENGE_OBJECT_JSON: &str = r#"{"messageId":"msg-id","interpreterJavascript":{"privateDoNotAccessOrElseSafeScriptWrappedValue":"safe-script","privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":"trusted-url"},"interpreterHash":"hash-1","program":"prog-1","globalName":"global-1","clientExperimentsStateBlob":"blob-1"}"#;

    #[test]
    fn decode_basic() {
        assert_eq!(decode_base64_variant("AQID"), Some(vec![1, 2, 3]));
    }

    #[test]
    fn decode_empty_is_empty() {
        assert_eq!(decode_base64_variant(""), Some(vec![]));
    }

    #[test]
    fn decode_variant_characters() {
        // [251, 255] is "+/8=" in the standard alphabet, so the variant
        // form exercises all three substitutions: '-' for '+', '_' for
        // '/' and '.' for '='.
        assert_eq!(decode_base64_variant("-_8."), Some(vec![251, 255]));
        // The same bytes without padding decode identically.
        assert_eq!(decode_base64_variant("-_8"), Some(vec![251, 255]));
    }

    #[test]
    fn decode_invalid_is_none() {
        assert_eq!(decode_base64_variant("not base64!"), None);
        assert_eq!(decode_base64_variant("A"), None);
        assert_eq!(decode_base64_variant("AQ=D"), None);
        assert_eq!(decode_base64_variant("AQID="), None);
        assert_eq!(decode_base64_variant("===="), None);
    }

    #[test]
    fn decode_round_trips_encoder() {
        let cases: [&[u8]; 5] = [b"", b"\x00", b"hi", b"hello", &[0xff, 0x00, 0x7f, 0x80]];
        for bytes in cases {
            assert_eq!(
                decode_base64_variant(&encode_base64_variant(bytes)),
                Some(bytes.to_vec())
            );
        }
    }

    #[test]
    fn render_literal_from_bytes() {
        assert_eq!(
            render_uint8_array_literal("AQID"),
            Some(String::from("new Uint8Array([1,2,3])"))
        );
    }

    #[test]
    fn render_literal_renders_unsigned_values() {
        assert_eq!(
            render_uint8_array_literal("-_8."),
            Some(String::from("new Uint8Array([251,255])"))
        );
    }

    #[test]
    fn render_literal_invalid_is_none() {
        assert_eq!(render_uint8_array_literal("%%%"), None);
    }

    #[test]
    fn descramble_round_trip() {
        let plain = r#"["a-challenge", {"k": 1}]"#;
        assert_eq!(
            descramble_challenge_string(&scramble(plain)),
            Some(String::from(plain))
        );
    }

    #[test]
    fn descramble_invalid_is_none() {
        assert_eq!(descramble_challenge_string("%%%"), None);
    }

    #[test]
    fn generate_it_parses_array_form() {
        assert_eq!(
            parse_generate_it_response(r#"["AQID", 7200]"#),
            Some((String::from("new Uint8Array([1,2,3])"), 7200))
        );
    }

    #[test]
    fn generate_it_rejects_non_json() {
        assert_eq!(parse_generate_it_response("not json"), None);
    }

    #[test]
    fn generate_it_rejects_object_forms() {
        assert_eq!(parse_generate_it_response(r#"{"unexpected": true}"#), None);
        // The K5 audit correction: the invented object form is NOT accepted.
        assert_eq!(
            parse_generate_it_response(r#"{"integrityToken": "t", "expirySeconds": 60}"#),
            None
        );
    }

    #[test]
    fn generate_it_rejects_wrong_typed_elements() {
        assert_eq!(parse_generate_it_response(r#"[7200, "AQID"]"#), None);
        assert_eq!(parse_generate_it_response(r#"["AQID", "7200"]"#), None);
        assert_eq!(parse_generate_it_response(r#"["AQID"]"#), None);
        assert_eq!(parse_generate_it_response(r#"["%%%", 7200]"#), None);
    }

    #[test]
    fn create_parses_element_zero_challenge_array() {
        let body = format!("[{CHALLENGE_ARRAY_JSON}]");
        assert_eq!(
            parse_create_response(&body),
            Some(String::from(CHALLENGE_OBJECT_JSON))
        );
    }

    #[test]
    fn create_parses_descrambled_element_one() {
        let body = format!(r#"[0, "{}"]"#, scramble(CHALLENGE_ARRAY_JSON));
        assert_eq!(
            parse_create_response(&body),
            Some(String::from(CHALLENGE_OBJECT_JSON))
        );
    }

    #[test]
    fn create_element_one_not_string_uses_element_zero() {
        let body = format!("[{CHALLENGE_ARRAY_JSON}, 42]");
        assert_eq!(
            parse_create_response(&body),
            Some(String::from(CHALLENGE_OBJECT_JSON))
        );
    }

    #[test]
    fn create_missing_required_field_is_none() {
        // No [4] program.
        let body = r#"[["msg-id", ["safe-script"], ["trusted-url"], "hash-1"]]"#;
        assert_eq!(parse_create_response(body), None);
        // No [0] messageId.
        let body = r#"[[null, ["safe-script"], ["trusted-url"], "hash-1", "prog-1", "global-1", "ignored", "blob-1"]]"#;
        assert_eq!(parse_create_response(body), None);
    }

    #[test]
    fn create_absent_wrapped_values_become_null() {
        let body = r#"[["m", [], null, "h", "p", "g", "ignored", "b"]]"#;
        let expected = r#"{"messageId":"m","interpreterJavascript":{"privateDoNotAccessOrElseSafeScriptWrappedValue":null,"privateDoNotAccessOrElseTrustedResourceUrlWrappedValue":null},"interpreterHash":"h","program":"p","globalName":"g","clientExperimentsStateBlob":"b"}"#;
        assert_eq!(parse_create_response(body), Some(String::from(expected)));
    }

    #[test]
    fn create_rejects_non_array_bodies() {
        assert_eq!(parse_create_response("not json"), None);
        assert_eq!(parse_create_response(r#"{"messageId": "m"}"#), None);
        assert_eq!(parse_create_response("[]"), None);
    }
}
