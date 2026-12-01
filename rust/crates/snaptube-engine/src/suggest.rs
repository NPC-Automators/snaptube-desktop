//! Search suggestions from Google's suggest endpoint.
//!
//! Port of `fetchSuggestions` in the Kotlin `engine/YtDlpService.kt`:
//! a GET to `https://suggestqueries.google.com/complete/search` with
//! `client=firefox`, `ds=yt` and the trimmed query. The response is a
//! JSON array whose second element is the list of suggestion strings;
//! at most 10 are kept. The Kotlin original wrapped the whole call in
//! `runCatching { … }.getOrDefault(emptyList())`, so every failure —
//! network error, non-2xx status, malformed body — yields an empty
//! list rather than an error, and [`fetch_suggestions`] keeps that
//! behaviour: its `EngineResult` is `Ok` for any completed lookup,
//! successful or not.

use crate::error::EngineResult;
use crate::net::http_client;

/// Base URL of the Google search-suggestions endpoint.
const SUGGEST_URL: &str = "https://suggestqueries.google.com/complete/search";

/// Maximum number of suggestions returned (Kotlin `.take(10)`).
const MAX_SUGGESTIONS: usize = 10;

/// Fetch up to 10 search suggestions for `query`.
///
/// A blank (or whitespace-only) query returns an empty vec without any
/// network traffic. Following the Kotlin original, lookup failures of
/// any kind also return an empty vec instead of an error — suggestions
/// are a typing aid, never a hard dependency of search.
pub async fn fetch_suggestions(query: &str) -> EngineResult<Vec<String>> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    Ok(fetch_suggestions_inner(trimmed).await.unwrap_or_default())
}

/// The fallible half of [`fetch_suggestions`]; any `Err` here is
/// collapsed to an empty vec by the caller, mirroring Kotlin's
/// `runCatching`/`getOrDefault`.
async fn fetch_suggestions_inner(query: &str) -> EngineResult<Vec<String>> {
    let client = http_client(None)?;
    let body = client
        .get(SUGGEST_URL)
        .query(&[("client", "firefox"), ("ds", "yt"), ("q", query)])
        .send()
        .await?
        .error_for_status()?
        .text()
        .await?;
    Ok(parse_suggestions(&body))
}

/// Parse a suggest-endpoint response body into suggestion strings.
///
/// Expected shape (the `client=firefox` JSON format):
/// `["<query>", ["suggestion", …], …]` — the suggestions are the
/// string elements of the array at index 1, capped at
/// [`MAX_SUGGESTIONS`]. Anything else — invalid JSON, a non-array
/// document, a missing or non-array second element — yields an empty
/// vec; non-string entries inside the suggestions array are skipped.
pub fn parse_suggestions(body: &str) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(body) else {
        return Vec::new();
    };
    let Some(suggestions) = value.get(1).and_then(serde_json::Value::as_array) else {
        return Vec::new();
    };
    suggestions
        .iter()
        .filter_map(serde_json::Value::as_str)
        .take(MAX_SUGGESTIONS)
        .map(str::to_string)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_typical_firefox_response() {
        let body = r#"["lofi",["lofi beats","lofi hip hop","lofi music","lofi girl"],[],{"google:suggestsubtypes":[[512],[512],[512],[512]]}]"#;
        assert_eq!(
            parse_suggestions(body),
            vec!["lofi beats", "lofi hip hop", "lofi music", "lofi girl"]
        );
    }

    #[test]
    fn parses_response_with_only_query_and_suggestions() {
        let body = r#"["arijit singh",["arijit singh songs","arijit singh new song"]]"#;
        assert_eq!(
            parse_suggestions(body),
            vec!["arijit singh songs", "arijit singh new song"]
        );
    }

    #[test]
    fn caps_at_ten_suggestions() {
        let body = r#"["q",["s1","s2","s3","s4","s5","s6","s7","s8","s9","s10","s11","s12"]]"#;
        let parsed = parse_suggestions(body);
        assert_eq!(parsed.len(), 10);
        assert_eq!(parsed[0], "s1");
        assert_eq!(parsed[9], "s10");
    }

    #[test]
    fn empty_suggestions_array_yields_empty_vec() {
        assert!(parse_suggestions(r#"["nothing matches",[]]"#).is_empty());
    }

    #[test]
    fn malformed_json_yields_empty_vec() {
        assert!(parse_suggestions("not json at all").is_empty());
        assert!(parse_suggestions("").is_empty());
        assert!(parse_suggestions(r#"["unterminated",["a"]"#).is_empty());
    }

    #[test]
    fn missing_second_element_yields_empty_vec() {
        assert!(parse_suggestions(r#"["lonely query"]"#).is_empty());
        assert!(parse_suggestions("[]").is_empty());
    }

    #[test]
    fn non_array_second_element_yields_empty_vec() {
        assert!(parse_suggestions(r#"["q","not an array"]"#).is_empty());
        assert!(parse_suggestions(r#"["q",{"suggestions":[]}]"#).is_empty());
        assert!(parse_suggestions(r#"["q",null]"#).is_empty());
    }

    #[test]
    fn non_object_or_array_document_yields_empty_vec() {
        assert!(parse_suggestions(r#""just a string""#).is_empty());
        assert!(parse_suggestions("42").is_empty());
        assert!(parse_suggestions("null").is_empty());
    }

    #[test]
    fn skips_non_string_entries_but_keeps_strings() {
        let body = r#"["q",["real",42,null,true,["nested"],"also real"]]"#;
        assert_eq!(parse_suggestions(body), vec!["real", "also real"]);
    }

    #[test]
    fn preserves_unicode_and_whitespace_in_suggestions() {
        let body = "[\"বাংলা গান\",[\"বাংলা গান নতুন\",\"  padded  \"]]";
        assert_eq!(
            parse_suggestions(body),
            vec!["বাংলা গান নতুন", "  padded  "]
        );
    }

    #[tokio::test]
    async fn blank_query_returns_empty_without_network() {
        assert!(fetch_suggestions("").await.unwrap().is_empty());
        assert!(fetch_suggestions("   \t ").await.unwrap().is_empty());
    }
}
