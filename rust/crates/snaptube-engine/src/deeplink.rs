//! Deep-link parsing for `snaptube://` URLs, ported from
//! `DeepLinkRouter.kt` in the Kotlin original.
//!
//! The Kotlin router turned an incoming `snaptube://…` URI (or a raw
//! command-line argument) into a `DeepLinkPayload` whose `action` was
//! `"share"`, `"download"`, `"play"` or `"focus"`, defaulting unknown
//! hosts to the share/sheet flow. The Rust contract narrows that
//! payload to the three actions the Tauri app acts on directly:
//!
//! - `snaptube://download?url=..&preset=..` → [`DeepLinkAction::Download`]
//! - `snaptube://open?url=..` → [`DeepLinkAction::OpenUrl`]
//! - `snaptube://share?url=..` → [`DeepLinkAction::Share`]
//!
//! As in Kotlin, the host names the action (case-insensitively),
//! `focus` is accepted as an alias of `open`, and any other / missing
//! host falls through to the share flow. The target `url` query
//! parameter is form-url-decoded, then validated and normalised via
//! `snaptube_core::detect` (`normalize_url`, which adds `https://`
//! when missing and strips tracking parameters, plus
//! `is_supported_url`, which rejects ad/tracker hosts and
//! non-http(s) targets). Unlike Kotlin — where a missing target for
//! `download` yielded `null` and for `share` a bare `focus` payload —
//! a missing, blank or unsupported target is an error here, because
//! every [`DeepLinkAction`] variant carries the target URL.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use url::Url;

use snaptube_core::detect::{is_supported_url, normalize_url};
use snaptube_core::CoreError;

use crate::error::{EngineError, EngineResult};

/// What a `snaptube://` deep link asks the app to do.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum DeepLinkAction {
    /// Bring the app forward on the given URL (`snaptube://open`).
    OpenUrl(String),
    /// Enqueue a download of `url`, optionally with a preset name
    /// taken verbatim from the `preset` query parameter
    /// (`snaptube://download`).
    Download {
        url: String,
        preset: Option<String>,
    },
    /// Open the share/format sheet for the given URL
    /// (`snaptube://share`, and the fallback for unknown hosts).
    Share(String),
}

/// Parse a `snaptube://` deep link into a [`DeepLinkAction`].
///
/// The `url` query parameter is required for every action and is
/// returned normalised (see the module docs). The `preset` parameter
/// of a `download` link is preserved trimmed and non-blank as
/// `Some(..)`; an absent or blank preset yields `None` (the Kotlin
/// router defaulted it to `"720p"` in the payload, but the contract
/// type is optional, so the defaulting is left to the caller).
///
/// # Errors
/// [`EngineError::Invalid`] for blank input, a non-`snaptube` scheme,
/// an unparseable URI, or a missing/blank `url` parameter;
/// [`EngineError::Core`] wrapping [`CoreError::InvalidUrl`] when the
/// target fails normalisation, or [`CoreError::UnsupportedPlatform`]
/// when the normalised target is not a supported (non-ad/tracker)
/// URL.
pub fn parse_deep_link(url: &str) -> EngineResult<DeepLinkAction> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err(EngineError::Invalid("empty deep link".to_string()));
    }

    // Kotlin checked the scheme case-insensitively before handing the
    // string to `java.net.URI`; `url::Url` also normalises the scheme
    // to lowercase, but reject foreign schemes explicitly so a plain
    // web URL is never mistaken for a deep link.
    let scheme = trimmed.split("://").next().unwrap_or("");
    if !scheme.eq_ignore_ascii_case("snaptube") {
        return Err(EngineError::Invalid(format!(
            "not a snaptube:// deep link: {trimmed}"
        )));
    }

    let parsed = Url::parse(trimmed)
        .map_err(|_| EngineError::Invalid(format!("malformed deep link: {trimmed}")))?;

    // The action is the host, as in Kotlin (`uri.host`, falling back
    // to the raw authority and then to the path for host-less forms
    // such as `snaptube:///download?…`). Hosts arrive lowercased from
    // the URL parser; the path fallback is lowercased here.
    let action = match parsed.host_str() {
        Some(host) if !host.is_empty() => host.to_ascii_lowercase(),
        _ => parsed
            .path()
            .trim_matches('/')
            .split('/')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase(),
    };

    let query = query_params(&parsed);
    let target = validated_target(&query, trimmed)?;

    match action.as_str() {
        "download" => {
            let preset = query
                .get("preset")
                .map(|value| value.trim())
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            Ok(DeepLinkAction::Download {
                url: target,
                preset,
            })
        }
        // Kotlin mapped both `focus` and `open` to its focus action;
        // the contract's `open` carries the target URL.
        "open" | "focus" => Ok(DeepLinkAction::OpenUrl(target)),
        // `share` and — mirroring the Kotlin `else` branch — every
        // unknown or missing host go through the share flow.
        _ => Ok(DeepLinkAction::Share(target)),
    }
}

/// Collect the query parameters of `parsed` into a map.
///
/// `Url::query_pairs` form-url-decodes keys and values (percent
/// escapes and `+` as space), matching Kotlin's `URLDecoder`-based
/// `parseQueryParams`; as there, a repeated key keeps its last value
/// and a key without `=` maps to an empty string.
fn query_params(parsed: &Url) -> HashMap<String, String> {
    parsed
        .query_pairs()
        .map(|(key, value)| (key.into_owned(), value.into_owned()))
        .collect()
}

/// Extract, normalise and validate the `url` query parameter.
fn validated_target(query: &HashMap<String, String>, raw_link: &str) -> EngineResult<String> {
    let raw_target = query
        .get("url")
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            EngineError::Invalid(format!("deep link is missing its url parameter: {raw_link}"))
        })?;

    // Propagates CoreError::InvalidUrl for unparseable targets.
    let normalized = normalize_url(raw_target)?;
    if !is_supported_url(&normalized) {
        return Err(EngineError::Core(CoreError::UnsupportedPlatform(
            normalized,
        )));
    }
    Ok(normalized)
}

#[cfg(test)]
mod tests {
    use super::*;

    const YT: &str = "https://www.youtube.com/watch?v=abc123";
    const YT_ENCODED: &str = "https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc123";

    #[test]
    fn download_with_preset() {
        let action = parse_deep_link(&format!(
            "snaptube://download?url={YT_ENCODED}&preset=720p"
        ))
        .expect("download link should parse");
        assert_eq!(
            action,
            DeepLinkAction::Download {
                url: YT.to_string(),
                preset: Some("720p".to_string()),
            }
        );
    }

    #[test]
    fn download_without_preset_is_none() {
        let action = parse_deep_link(&format!("snaptube://download?url={YT_ENCODED}"))
            .expect("download link should parse");
        assert_eq!(
            action,
            DeepLinkAction::Download {
                url: YT.to_string(),
                preset: None,
            }
        );
    }

    #[test]
    fn download_with_blank_preset_is_none() {
        let action =
            parse_deep_link(&format!("snaptube://download?url={YT_ENCODED}&preset=%20"))
                .expect("download link should parse");
        assert_eq!(
            action,
            DeepLinkAction::Download {
                url: YT.to_string(),
                preset: None,
            }
        );
    }

    #[test]
    fn open_link() {
        let action = parse_deep_link(&format!("snaptube://open?url={YT_ENCODED}"))
            .expect("open link should parse");
        assert_eq!(action, DeepLinkAction::OpenUrl(YT.to_string()));
    }

    #[test]
    fn focus_is_an_open_alias() {
        let action = parse_deep_link(&format!("snaptube://focus?url={YT_ENCODED}"))
            .expect("focus link should parse");
        assert_eq!(action, DeepLinkAction::OpenUrl(YT.to_string()));
    }

    #[test]
    fn share_link() {
        let action = parse_deep_link(&format!("snaptube://share?url={YT_ENCODED}"))
            .expect("share link should parse");
        assert_eq!(action, DeepLinkAction::Share(YT.to_string()));
    }

    #[test]
    fn unknown_host_falls_back_to_share() {
        // Kotlin's `else` branch: unknown hosts open the share sheet.
        let action = parse_deep_link(&format!("snaptube://sheet?url={YT_ENCODED}"))
            .expect("unknown-host link should parse as share");
        assert_eq!(action, DeepLinkAction::Share(YT.to_string()));
    }

    #[test]
    fn scheme_and_host_are_case_insensitive() {
        let action = parse_deep_link(&format!("SNAPTUBE://DOWNLOAD?url={YT_ENCODED}"))
            .expect("uppercase link should parse");
        assert_eq!(
            action,
            DeepLinkAction::Download {
                url: YT.to_string(),
                preset: None,
            }
        );
    }

    #[test]
    fn target_is_url_decoded_and_normalised() {
        // Bare host (scheme added) plus a tracking parameter that
        // `normalize_url` strips; the real `v` parameter survives.
        // The host is NOT upgraded to www. — Kotlin's
        // FormatUtils.normalizeUrl only prepends the scheme.
        let action = parse_deep_link(
            "snaptube://share?url=youtube.com%2Fwatch%3Fv%3Dabc123%26utm_source%3Dfeed",
        )
        .expect("share link should parse");
        assert_eq!(
            action,
            DeepLinkAction::Share("https://youtube.com/watch?v=abc123".to_string())
        );
    }

    #[test]
    fn unencoded_target_url_is_accepted() {
        let action = parse_deep_link("snaptube://open?url=https://youtu.be/abc123")
            .expect("open link should parse");
        assert_eq!(
            action,
            DeepLinkAction::OpenUrl("https://youtu.be/abc123".to_string())
        );
    }

    #[test]
    fn surrounding_whitespace_is_trimmed() {
        let action = parse_deep_link(&format!("  snaptube://share?url={YT_ENCODED}  "))
            .expect("padded link should parse");
        assert_eq!(action, DeepLinkAction::Share(YT.to_string()));
    }

    #[test]
    fn missing_url_parameter_is_an_error() {
        assert!(matches!(
            parse_deep_link("snaptube://download?preset=720p"),
            Err(EngineError::Invalid(_))
        ));
        assert!(matches!(
            parse_deep_link("snaptube://share"),
            Err(EngineError::Invalid(_))
        ));
        assert!(matches!(
            parse_deep_link("snaptube://open?url=%20"),
            Err(EngineError::Invalid(_))
        ));
    }

    #[test]
    fn blank_and_foreign_inputs_are_errors() {
        assert!(matches!(parse_deep_link(""), Err(EngineError::Invalid(_))));
        assert!(matches!(
            parse_deep_link("   "),
            Err(EngineError::Invalid(_))
        ));
        // A plain web URL is not a deep link.
        assert!(matches!(
            parse_deep_link(YT),
            Err(EngineError::Invalid(_))
        ));
        assert!(matches!(
            parse_deep_link("https://example.com/download?url=x"),
            Err(EngineError::Invalid(_))
        ));
    }

    #[test]
    fn invalid_target_url_is_a_core_error() {
        // "notaurl" has no plausible domain host once https:// is added.
        let result = parse_deep_link("snaptube://download?url=notaurl");
        assert!(matches!(result, Err(EngineError::Core(CoreError::InvalidUrl(_)))));
    }

    #[test]
    fn ad_tracker_target_is_rejected() {
        let result = parse_deep_link(
            "snaptube://share?url=https%3A%2F%2Fdoubleclick.net%2Fads%2F123",
        );
        assert!(matches!(
            result,
            Err(EngineError::Core(CoreError::UnsupportedPlatform(_)))
        ));
    }

    #[test]
    fn non_http_target_scheme_is_rejected() {
        let result = parse_deep_link("snaptube://download?url=ftp%3A%2F%2Fexample.com%2Ffile");
        assert!(result.is_err());
    }

    #[test]
    fn actions_serialise_camel_case() {
        let download = DeepLinkAction::Download {
            url: YT.to_string(),
            preset: Some("720p".to_string()),
        };
        let json = serde_json::to_string(&download).expect("serialise download");
        assert!(json.contains("\"download\""), "unexpected json: {json}");
        assert!(json.contains("\"url\""), "unexpected json: {json}");
        assert!(json.contains("\"preset\""), "unexpected json: {json}");

        let back: DeepLinkAction = serde_json::from_str(&json).expect("deserialise download");
        assert_eq!(back, download);

        let share: DeepLinkAction =
            serde_json::from_str(&format!("{{\"share\":\"{YT}\"}}")).expect("deserialise share");
        assert_eq!(share, DeepLinkAction::Share(YT.to_string()));
    }
}
