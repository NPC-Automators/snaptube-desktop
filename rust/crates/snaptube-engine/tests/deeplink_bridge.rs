//! Integration tests for deep links and the extension bridge DTOs.
//!
//! Exercises only the public `snaptube_engine` API named in
//! `rust/CONTRACT.md`, the way the Tauri app and the browser
//! extension consume it:
//!
//! - `deeplink::parse_deep_link` — the three contract actions
//!   (`snaptube://download?url=..&preset=..`,
//!   `snaptube://open?url=..`, `snaptube://share?url=..`), ported
//!   from the Kotlin `DeepLinkRouter` cases in
//!   `SnaptubeDesktopTests.deepLinkRouterParsesSnaptubeSchemesAndMediaUrls`
//!   and narrowed to the contract's `DeepLinkAction` type: `focus`
//!   is an alias of `open`, unknown hosts (including Kotlin's
//!   `play`) fall through to `share`, the target `url` parameter is
//!   form-url-decoded, normalised via core (scheme added, tracking
//!   parameters stripped) and validated (ad/tracker and non-http(s)
//!   targets are rejected), and a missing/blank target is an error
//!   for every action.
//! - `bridge_model` DTOs — every DTO the unchanged JS extension
//!   exchanges with the bridge (`BridgeHealth`, `ShareRequest`,
//!   `ExtractRequest`, `BridgeDownloadRequest`, `PlayRequest`,
//!   `CookiesRequest`, `TaskActionRequest`, `BridgeQueueItem`,
//!   `BridgeQueueResponse`, `BridgeActionResponse`,
//!   `BridgeErrorResponse`) serializes with exactly the camelCase
//!   field names the extension sends/expects — never snake_case —
//!   and deserializes the extension's real payload shapes leniently
//!   (missing optional fields default, unknown fields are ignored).
//! - `DeepLinkAction` itself crosses the Tauri boundary, so its
//!   serde form is checked too: externally tagged, camelCase
//!   variant names (`openUrl` / `download` / `share`).

use std::collections::BTreeSet;

use serde_json::{json, Value};

use snaptube_core::{CoreError, DownloadJob, DownloadStatus, Platform, PresetKind};
use snaptube_engine::bridge_model::{
    BridgeActionResponse, BridgeDownloadRequest, BridgeErrorResponse, BridgeHealth,
    BridgeQueueItem, BridgeQueueResponse, CookiesRequest, ExtractRequest, PlayRequest,
    ShareRequest, TaskActionRequest, BRIDGE_APP_NAME, DEFAULT_BRIDGE_PORT,
};
use snaptube_engine::deeplink::{parse_deep_link, DeepLinkAction};
use snaptube_engine::EngineError;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// The exact key set of a serialized JSON object.
fn key_set(value: &Value) -> BTreeSet<String> {
    value
        .as_object()
        .expect("serialized DTO should be a JSON object")
        .keys()
        .cloned()
        .collect()
}

fn expected_keys(keys: &[&str]) -> BTreeSet<String> {
    keys.iter().map(|key| (*key).to_string()).collect()
}

/// Assert no key of a serialized DTO is the snake_case spelling of
/// any of its fields: the extension only knows the camelCase names.
fn assert_no_snake_case_keys(value: &Value) {
    for key in key_set(value) {
        assert!(
            !key.contains('_'),
            "bridge DTO key {key:?} must be camelCase, not snake_case, in {value}"
        );
    }
}

fn sample_job(status: DownloadStatus, progress: f64) -> DownloadJob {
    DownloadJob {
        id: "job-1".to_string(),
        url: "https://www.youtube.com/watch?v=abc123".to_string(),
        title: "Sample Video".to_string(),
        platform: Platform::YouTube,
        format_id: Some("22".to_string()),
        preset: PresetKind::High720,
        output_path: "/downloads/Sample Video.mp4".to_string(),
        status,
        progress,
        speed_bps: Some(1_048_576),
        eta_secs: Some(30),
        filesize: Some(10_485_760),
        downloaded: 4_456_448,
        error: None,
        created_at: 1_700_000_000,
        updated_at: 1_700_000_000,
    }
}

// ---------------------------------------------------------------------------
// parse_deep_link: the three contract actions
// ---------------------------------------------------------------------------

#[test]
fn download_action_with_preset_from_kotlin_example() {
    // Kotlin test link: preset, vault and referer ride along; the
    // contract type keeps only url + preset (vault/referer are
    // ignored, as are all unknown query parameters).
    let action = parse_deep_link(
        "snaptube://download?url=https%3A%2F%2Fvimeo.com%2F123\
         &preset=classic_mp3&vault=1&referer=https%3A%2F%2Fvimeo.com",
    )
    .expect("download deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: Some("classic_mp3".to_string()),
        }
    );
}

#[test]
fn download_action_without_or_with_blank_preset_is_none() {
    let no_preset =
        parse_deep_link("snaptube://download?url=https%3A%2F%2Fyoutu.be%2FdQw4w9WgXcQ")
            .expect("download deep link should parse");
    assert_eq!(
        no_preset,
        DeepLinkAction::Download {
            url: "https://youtu.be/dQw4w9WgXcQ".to_string(),
            preset: None,
        }
    );

    // A blank (whitespace-only, percent-encoded) preset is no preset.
    let blank_preset = parse_deep_link(
        "snaptube://download?url=https%3A%2F%2Fyoutu.be%2FdQw4w9WgXcQ&preset=%20%20",
    )
    .expect("download deep link should parse");
    assert_eq!(blank_preset, no_preset);
}

#[test]
fn download_preset_is_url_decoded_and_trimmed() {
    let action = parse_deep_link(
        "snaptube://download?url=https%3A%2F%2Fvimeo.com%2F123&preset=%20720p%20",
    )
    .expect("download deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: Some("720p".to_string()),
        }
    );
}

#[test]
fn open_action_and_focus_alias() {
    let open = parse_deep_link(
        "snaptube://open?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc123",
    )
    .expect("open deep link should parse");
    assert_eq!(
        open,
        DeepLinkAction::OpenUrl("https://www.youtube.com/watch?v=abc123".to_string())
    );

    // Kotlin mapped both `focus` and `open` to its focus action; the
    // contract's `focus` is an alias of `open` (with a target URL).
    let focus = parse_deep_link(
        "snaptube://focus?url=https%3A%2F%2Fwww.youtube.com%2Fwatch%3Fv%3Dabc123",
    )
    .expect("focus deep link should parse");
    assert_eq!(focus, open);
}

#[test]
fn share_action_from_kotlin_example() {
    // Kotlin test link: title/mode ride along but are not part of
    // the contract's Share(String) payload.
    let action = parse_deep_link(
        "snaptube://share?url=https%3A%2F%2Fyoutu.be%2FdQw4w9WgXcQ&title=Demo%20Track&mode=sheet",
    )
    .expect("share deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Share("https://youtu.be/dQw4w9WgXcQ".to_string())
    );
}

#[test]
fn unknown_hosts_fall_through_to_share() {
    // Kotlin's `else` branch opened the share sheet for any other
    // host — including its own `play` host, which has no variant in
    // the contract type and therefore also lands on Share.
    for host in ["play", "sheet", "whatever"] {
        let action = parse_deep_link(&format!(
            "snaptube://{host}?url=https%3A%2F%2Fsoundcloud.com%2Fa%2Fb"
        ))
        .unwrap_or_else(|err| panic!("{host} deep link should parse as share: {err}"));
        assert_eq!(
            action,
            DeepLinkAction::Share("https://soundcloud.com/a/b".to_string()),
            "host {host} should fall through to share"
        );
    }
}

#[test]
fn scheme_and_host_are_case_insensitive() {
    let action = parse_deep_link(
        "SNAPTUBE://DOWNLOAD?url=https%3A%2F%2Fvimeo.com%2F123&preset=720p",
    )
    .expect("uppercase deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: Some("720p".to_string()),
        }
    );
}

#[test]
fn hostless_path_form_names_the_action() {
    // `snaptube:///download?…` carries the action in the path.
    let action = parse_deep_link(
        "snaptube:///download?url=https%3A%2F%2Fvimeo.com%2F123",
    )
    .expect("host-less deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: None,
        }
    );
}

#[test]
fn target_is_decoded_normalised_and_tracking_stripped() {
    // Bare host: https:// is added; utm_*/fbclid/si parameters of the
    // *target* URL are stripped while real parameters survive.
    let action = parse_deep_link(
        "snaptube://share?url=youtube.com%2Fwatch%3Fv%3Dabc123\
         %26utm_source%3Dfeed%26fbclid%3Dxyz%26si%3Dabc%26t%3D42",
    )
    .expect("share deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Share("https://youtube.com/watch?v=abc123&t=42".to_string())
    );
}

#[test]
fn unencoded_target_and_surrounding_whitespace_are_accepted() {
    let action = parse_deep_link("  snaptube://open?url=https://youtu.be/abc123  ")
        .expect("padded deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::OpenUrl("https://youtu.be/abc123".to_string())
    );
}

#[test]
fn repeated_url_parameter_keeps_the_last_value() {
    // Mirrors Kotlin's parseQueryParams, where a repeated key
    // overwrites the earlier value.
    let action = parse_deep_link(
        "snaptube://share?url=https%3A%2F%2Fvimeo.com%2F111\
         &url=https%3A%2F%2Fvimeo.com%2F222",
    )
    .expect("share deep link should parse");
    assert_eq!(
        action,
        DeepLinkAction::Share("https://vimeo.com/222".to_string())
    );
}

// ---------------------------------------------------------------------------
// parse_deep_link: errors
// ---------------------------------------------------------------------------

#[test]
fn missing_or_blank_url_parameter_is_invalid_for_every_action() {
    for link in [
        "snaptube://download",
        "snaptube://download?preset=720p",
        "snaptube://open",
        "snaptube://share",
        "snaptube://share?url=",
        "snaptube://share?url=%20",
        // Unlike Kotlin — whose bare `snaptube://focus` produced a
        // focus payload — every contract action carries a target, so
        // a target-less focus link is an error too.
        "snaptube://focus",
        "snaptube://",
    ] {
        assert!(
            matches!(parse_deep_link(link), Err(EngineError::Invalid(_))),
            "{link} should be an Invalid error, got {:?}",
            parse_deep_link(link)
        );
    }
}

#[test]
fn blank_and_foreign_scheme_inputs_are_invalid() {
    for input in [
        "",
        "   ",
        // A plain web URL is not a deep link, even a download-shaped one.
        "https://www.youtube.com/watch?v=abc123",
        "https://example.com/download?url=https://vimeo.com/123",
        "http://snaptube/download?url=https://vimeo.com/123",
        "snaptube:download?url=https://vimeo.com/123",
    ] {
        assert!(
            matches!(parse_deep_link(input), Err(EngineError::Invalid(_))),
            "{input:?} should be an Invalid error, got {:?}",
            parse_deep_link(input)
        );
    }
}

#[test]
fn invalid_target_url_is_a_core_invalid_url_error() {
    // No plausible domain host once https:// is added.
    assert!(matches!(
        parse_deep_link("snaptube://download?url=notaurl"),
        Err(EngineError::Core(CoreError::InvalidUrl(_)))
    ));
}

#[test]
fn ad_tracker_target_is_an_unsupported_platform_error() {
    for target in [
        "https%3A%2F%2Fdoubleclick.net%2Fads%2F123",
        "https%3A%2F%2Fads.doubleclick.net%2Fgampad%2Fads",
        "https%3A%2F%2Fwww.googlesyndication.com%2Fpagead%2Fads",
    ] {
        let link = format!("snaptube://share?url={target}");
        assert!(
            matches!(
                parse_deep_link(&link),
                Err(EngineError::Core(CoreError::UnsupportedPlatform(_)))
            ),
            "{link} should be rejected as unsupported, got {:?}",
            parse_deep_link(&link)
        );
    }
}

#[test]
fn non_http_target_scheme_is_rejected() {
    assert!(parse_deep_link("snaptube://download?url=ftp%3A%2F%2Fexample.com%2Ffile").is_err());
    assert!(
        parse_deep_link("snaptube://share?url=javascript%3Aalert%281%29").is_err()
    );
}

// ---------------------------------------------------------------------------
// DeepLinkAction serde (crosses the Tauri boundary)
// ---------------------------------------------------------------------------

#[test]
fn deep_link_actions_serialize_with_camel_case_variant_names() {
    // Newtype variants: externally tagged by their camelCase name.
    let open = serde_json::to_value(DeepLinkAction::OpenUrl(
        "https://youtu.be/abc123".to_string(),
    ))
    .unwrap();
    assert_eq!(open, json!({ "openUrl": "https://youtu.be/abc123" }));

    let share = serde_json::to_value(DeepLinkAction::Share(
        "https://vimeo.com/123".to_string(),
    ))
    .unwrap();
    assert_eq!(share, json!({ "share": "https://vimeo.com/123" }));

    // Struct variant: tag `download`, fields `url` / `preset`.
    let download = serde_json::to_value(DeepLinkAction::Download {
        url: "https://vimeo.com/123".to_string(),
        preset: Some("classic_mp3".to_string()),
    })
    .unwrap();
    assert_eq!(
        download,
        json!({ "download": { "url": "https://vimeo.com/123", "preset": "classic_mp3" } })
    );
    assert_eq!(
        key_set(&download["download"]),
        expected_keys(&["url", "preset"])
    );

    // A missing preset is an explicit null, and round-trips as None.
    let no_preset = serde_json::to_value(DeepLinkAction::Download {
        url: "https://vimeo.com/123".to_string(),
        preset: None,
    })
    .unwrap();
    assert_eq!(
        no_preset,
        json!({ "download": { "url": "https://vimeo.com/123", "preset": null } })
    );
}

#[test]
fn deep_link_actions_round_trip_through_json() {
    for action in [
        DeepLinkAction::OpenUrl("https://youtu.be/abc123".to_string()),
        DeepLinkAction::Share("https://vimeo.com/123".to_string()),
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: Some("720p".to_string()),
        },
        DeepLinkAction::Download {
            url: "https://vimeo.com/123".to_string(),
            preset: None,
        },
    ] {
        let text = serde_json::to_string(&action).unwrap();
        let back: DeepLinkAction = serde_json::from_str(&text).unwrap();
        assert_eq!(back, action, "round trip failed for {text}");
    }

    // Deserializing the extension/app-side spellings directly.
    let share: DeepLinkAction =
        serde_json::from_str(r#"{"share":"https://youtu.be/abc123"}"#).unwrap();
    assert_eq!(
        share,
        DeepLinkAction::Share("https://youtu.be/abc123".to_string())
    );
    let open: DeepLinkAction =
        serde_json::from_str(r#"{"openUrl":"https://youtu.be/abc123"}"#).unwrap();
    assert_eq!(
        open,
        DeepLinkAction::OpenUrl("https://youtu.be/abc123".to_string())
    );
    // Snake_case / PascalCase variant spellings are not accepted.
    assert!(serde_json::from_str::<DeepLinkAction>(
        r#"{"open_url":"https://youtu.be/abc123"}"#
    )
    .is_err());
    assert!(serde_json::from_str::<DeepLinkAction>(
        r#"{"OpenUrl":"https://youtu.be/abc123"}"#
    )
    .is_err());
}

#[test]
fn parsed_deep_links_serialize_to_their_contract_form() {
    // End to end: parse, then check the JSON the frontend receives.
    let action =
        parse_deep_link("snaptube://download?url=https%3A%2F%2Fvimeo.com%2F123&preset=720p")
            .unwrap();
    assert_eq!(
        serde_json::to_value(&action).unwrap(),
        json!({ "download": { "url": "https://vimeo.com/123", "preset": "720p" } })
    );
}

// ---------------------------------------------------------------------------
// Bridge DTOs: health
// ---------------------------------------------------------------------------

#[test]
fn bridge_health_serializes_exactly_ok_app_version() {
    let health = BridgeHealth::new();
    assert!(health.ok);
    assert_eq!(health.app, BRIDGE_APP_NAME);
    assert_eq!(health.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(BridgeHealth::default(), health);

    let value = serde_json::to_value(&health).unwrap();
    assert_eq!(key_set(&value), expected_keys(&["ok", "app", "version"]));
    assert_eq!(value["ok"], true);
    assert_eq!(value["app"], "SnaptubeDesktop");
    assert_no_snake_case_keys(&value);

    let back: BridgeHealth = serde_json::from_value(value).unwrap();
    assert_eq!(back, health);
}

#[test]
fn default_bridge_port_matches_the_extension_probe() {
    assert_eq!(DEFAULT_BRIDGE_PORT, 17420);
}

// ---------------------------------------------------------------------------
// Bridge DTOs: request payloads the extension sends
// ---------------------------------------------------------------------------

#[test]
fn share_request_uses_camel_case_field_names() {
    // Full payload as sent by shareToDesktop (popup/background).
    let req: ShareRequest = serde_json::from_str(
        r##"{
            "url": "https://www.youtube.com/watch?v=abc123",
            "title": "Some Title",
            "mode": "sheet",
            "privateToVault": true,
            "customDir": "/data/private",
            "referer": "https://www.youtube.com/",
            "cookiesText": "# Netscape HTTP Cookie File"
        }"##,
    )
    .unwrap();
    assert_eq!(req.url, "https://www.youtube.com/watch?v=abc123");
    assert_eq!(req.title.as_deref(), Some("Some Title"));
    assert_eq!(req.mode.as_deref(), Some("sheet"));
    assert!(req.private_to_vault);
    assert_eq!(req.custom_dir.as_deref(), Some("/data/private"));
    assert_eq!(req.referer.as_deref(), Some("https://www.youtube.com/"));
    assert_eq!(req.cookies_text.as_deref(), Some("# Netscape HTTP Cookie File"));

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&[
            "url",
            "title",
            "mode",
            "privateToVault",
            "customDir",
            "referer",
            "cookiesText",
        ])
    );
    assert_no_snake_case_keys(&value);
    assert_eq!(value["privateToVault"], true);
    assert_eq!(value["cookiesText"], "# Netscape HTTP Cookie File");

    let back: ShareRequest = serde_json::from_value(value).unwrap();
    assert_eq!(back, req);
}

#[test]
fn share_request_defaults_missing_fields_and_ignores_unknown_keys() {
    let req: ShareRequest =
        serde_json::from_str(r#"{"url":"https://vimeo.com/1","futureField":3}"#).unwrap();
    assert_eq!(req.url, "https://vimeo.com/1");
    assert_eq!(req.title, None);
    assert_eq!(req.mode, None);
    assert!(!req.private_to_vault);
    assert_eq!(req.custom_dir, None);
    assert_eq!(req.referer, None);
    assert_eq!(req.cookies_text, None);

    // The snake_case spelling is just another unknown key: it must
    // not populate the field.
    let req: ShareRequest =
        serde_json::from_str(r#"{"url":"https://vimeo.com/1","private_to_vault":true}"#)
            .unwrap();
    assert!(!req.private_to_vault);
}

#[test]
fn extract_request_uses_camel_case_cookies_text() {
    // extractFormatsViaDesktop sends exactly { url, title, cookiesText }.
    let req: ExtractRequest = serde_json::from_str(
        r#"{"url":"https://youtu.be/abc123","title":"T","cookiesText":"cookies"}"#,
    )
    .unwrap();
    assert_eq!(req.url, "https://youtu.be/abc123");
    assert_eq!(req.title.as_deref(), Some("T"));
    assert_eq!(req.cookies_text.as_deref(), Some("cookies"));

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&["url", "title", "cookiesText"])
    );
    assert_no_snake_case_keys(&value);
}

#[test]
fn bridge_download_request_uses_camel_case_field_names() {
    // Quick-download shape from downloadViaDesktop call sites.
    let req: BridgeDownloadRequest = serde_json::from_str(
        r#"{
            "url": "https://www.youtube.com/watch?v=abc123",
            "title": "Some Title",
            "preset": "720p",
            "formatId": "22",
            "privateToVault": true,
            "referer": "https://www.youtube.com/",
            "cookiesText": "cookies"
        }"#,
    )
    .unwrap();
    assert_eq!(req.url, "https://www.youtube.com/watch?v=abc123");
    assert_eq!(req.preset.as_deref(), Some("720p"));
    assert_eq!(req.format_id.as_deref(), Some("22"));
    assert!(req.private_to_vault);

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&[
            "url",
            "title",
            "preset",
            "formatId",
            "media",
            "format",
            "playlistItems",
            "customTitle",
            "subtitleLang",
            "customDir",
            "privateToVault",
            "referer",
            "cookiesText",
        ])
    );
    assert_no_snake_case_keys(&value);
    assert_eq!(value["formatId"], "22");
    assert_eq!(value["playlistItems"], json!([]));

    let back: BridgeDownloadRequest = serde_json::from_value(value).unwrap();
    assert_eq!(back, req);
}

#[test]
fn bridge_download_request_parses_format_sheet_and_playlist_shapes() {
    // Format-sheet shape: no `url`; media/format are opaque objects,
    // the naming fields are customTitle / subtitleLang.
    let req: BridgeDownloadRequest = serde_json::from_str(
        r#"{
            "media": {"id": "abc123", "title": "Some Title"},
            "format": {"formatId": "22", "title": "720p"},
            "customTitle": "My Name",
            "subtitleLang": "en",
            "customDir": "/data/videos",
            "privateToVault": true,
            "referer": "https://www.youtube.com/",
            "cookiesText": "cookies"
        }"#,
    )
    .unwrap();
    assert_eq!(req.url, "");
    assert_eq!(req.custom_title.as_deref(), Some("My Name"));
    assert_eq!(req.subtitle_lang.as_deref(), Some("en"));
    assert_eq!(req.custom_dir.as_deref(), Some("/data/videos"));
    assert_eq!(req.media.as_ref().unwrap()["id"], "abc123");
    assert_eq!(req.format.as_ref().unwrap()["formatId"], "22");

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["customTitle"], "My Name");
    assert_eq!(value["subtitleLang"], "en");
    assert_eq!(value["customDir"], "/data/videos");
    assert_no_snake_case_keys(&value);

    // Playlist shape: playlistItems instead of a single url.
    let req: BridgeDownloadRequest = serde_json::from_str(
        r#"{
            "playlistItems": [{"id": "a"}, {"id": "b"}],
            "format": {"formatId": "140"},
            "privateToVault": false,
            "referer": "",
            "cookiesText": ""
        }"#,
    )
    .unwrap();
    assert_eq!(req.playlist_items.len(), 2);
    assert_eq!(req.playlist_items[1]["id"], "b");
    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(value["playlistItems"].as_array().unwrap().len(), 2);

    // Snake_case spellings do not populate the camelCase fields.
    let req: BridgeDownloadRequest =
        serde_json::from_str(r#"{"url":"https://vimeo.com/1","format_id":"140"}"#).unwrap();
    assert_eq!(req.format_id, None);
}

#[test]
fn play_request_uses_camel_case_audio_only() {
    // playInDesktop sends { url, title, audioOnly }.
    let req: PlayRequest = serde_json::from_str(
        r#"{"url":"https://example.com/a.mp3","title":"Song","audioOnly":true}"#,
    )
    .unwrap();
    assert!(req.audio_only);
    assert_eq!(req.title.as_deref(), Some("Song"));

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&["url", "title", "audioOnly"])
    );
    assert_eq!(value["audioOnly"], true);
    assert_no_snake_case_keys(&value);

    // audioOnly defaults to false when the extension omits it.
    let req: PlayRequest =
        serde_json::from_str(r#"{"url":"https://example.com/v.mp4"}"#).unwrap();
    assert!(!req.audio_only);
}

#[test]
fn cookies_request_uses_camel_case_and_defaults_set_as_default() {
    // syncCookiesToDesktop sends { cookiesText, setAsDefault }.
    let req: CookiesRequest =
        serde_json::from_str(r#"{"cookiesText":"cookies","setAsDefault":false}"#).unwrap();
    assert_eq!(req.cookies_text, "cookies");
    assert!(!req.set_as_default);

    // Omitted setAsDefault keeps the Kotlin default of true.
    let req: CookiesRequest = serde_json::from_str(r#"{"cookiesText":"cookies"}"#).unwrap();
    assert!(req.set_as_default);
    assert!(CookiesRequest::default().set_as_default);

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&["cookiesText", "setAsDefault"])
    );
    assert_no_snake_case_keys(&value);
}

#[test]
fn task_action_request_uses_camel_case_task_id() {
    // performTaskAction sends { taskId, action }.
    let req: TaskActionRequest =
        serde_json::from_str(r#"{"taskId":"job-1","action":"pause"}"#).unwrap();
    assert_eq!(req.task_id, "job-1");
    assert_eq!(req.action, "pause");

    let value = serde_json::to_value(&req).unwrap();
    assert_eq!(key_set(&value), expected_keys(&["taskId", "action"]));
    assert_eq!(value["taskId"], "job-1");
    assert_no_snake_case_keys(&value);
}

// ---------------------------------------------------------------------------
// Bridge DTOs: queue / action / error responses
// ---------------------------------------------------------------------------

#[test]
fn bridge_queue_item_uses_camel_case_and_lowercase_status() {
    let item = BridgeQueueItem::from(&sample_job(DownloadStatus::Running, 42.5));
    assert_eq!(item.id, "job-1");
    assert_eq!(item.title, "Sample Video");
    assert_eq!(item.status, DownloadStatus::Running);
    assert_eq!(item.progress, 42.5);

    let value = serde_json::to_value(&item).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&["id", "title", "status", "progress"])
    );
    // DownloadStatus crosses the wire lowercase, per the contract.
    assert_eq!(value["status"], "running");
    assert_eq!(value["progress"], 42.5);
    assert_no_snake_case_keys(&value);

    // Every status name the extension can render.
    for (status, name) in [
        (DownloadStatus::Queued, "queued"),
        (DownloadStatus::Running, "running"),
        (DownloadStatus::Paused, "paused"),
        (DownloadStatus::Completed, "completed"),
        (DownloadStatus::Failed, "failed"),
        (DownloadStatus::Cancelled, "cancelled"),
    ] {
        let item = BridgeQueueItem::from(&sample_job(status, 0.0));
        assert_eq!(serde_json::to_value(&item).unwrap()["status"], name);
        let back: BridgeQueueItem = serde_json::from_value(
            serde_json::to_value(&item).unwrap(),
        )
        .unwrap();
        assert_eq!(back, item);
    }

    // The owned-Job conversion agrees with the borrowed one.
    assert_eq!(
        BridgeQueueItem::from(sample_job(DownloadStatus::Running, 42.5)),
        item
    );
}

#[test]
fn bridge_queue_response_uses_camel_case_active_count() {
    let response = BridgeQueueResponse::new(vec![
        BridgeQueueItem::from(&sample_job(DownloadStatus::Queued, 0.0)),
        BridgeQueueItem::from(&sample_job(DownloadStatus::Running, 10.0)),
        BridgeQueueItem::from(&sample_job(DownloadStatus::Completed, 100.0)),
        BridgeQueueItem::from(&sample_job(DownloadStatus::Failed, 55.0)),
    ]);
    assert!(response.ok);
    // Only queued + running count as active.
    assert_eq!(response.active_count, 2);
    assert_eq!(response.tasks.len(), 4);

    let value = serde_json::to_value(&response).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&["ok", "activeCount", "tasks"])
    );
    assert_eq!(value["activeCount"], 2);
    assert_no_snake_case_keys(&value);

    let back: BridgeQueueResponse = serde_json::from_value(value).unwrap();
    assert_eq!(back, response);

    // An empty queue is still ok, with no active tasks.
    let empty = BridgeQueueResponse::new(Vec::new());
    assert!(empty.ok);
    assert_eq!(empty.active_count, 0);
    assert!(empty.tasks.is_empty());
}

#[test]
fn bridge_action_response_uses_camel_case_tasks_queued() {
    let resp = BridgeActionResponse::ok("download", "Queued 720p");
    assert!(resp.ok);
    assert_eq!(resp.action, "download");
    assert_eq!(resp.message, "Queued 720p");
    assert_eq!(resp.task, None);
    assert_eq!(resp.tasks_queued, 0);

    let value = serde_json::to_value(&resp).unwrap();
    assert_eq!(
        key_set(&value),
        expected_keys(&[
            "ok",
            "action",
            "message",
            "url",
            "task",
            "tasksQueued",
            "path",
        ])
    );
    assert_eq!(value["tasksQueued"], 0);
    assert_no_snake_case_keys(&value);

    // A reply carrying a queue item nests the item's camelCase shape.
    let mut resp = BridgeActionResponse::ok("download", "Queued");
    resp.task = Some(BridgeQueueItem::from(&sample_job(
        DownloadStatus::Queued,
        0.0,
    )));
    resp.tasks_queued = 1;
    let value = serde_json::to_value(&resp).unwrap();
    assert_eq!(value["tasksQueued"], 1);
    assert_eq!(value["task"]["id"], "job-1");
    assert_eq!(value["task"]["status"], "queued");
    let back: BridgeActionResponse = serde_json::from_value(value).unwrap();
    assert_eq!(back, resp);
}

#[test]
fn bridge_error_response_is_ok_false_plus_error() {
    let resp = BridgeErrorResponse::new("Missing url");
    assert!(!resp.ok);
    assert_eq!(resp.error, "Missing url");

    let value = serde_json::to_value(&resp).unwrap();
    assert_eq!(key_set(&value), expected_keys(&["ok", "error"]));
    assert_eq!(
        serde_json::to_string(&resp).unwrap(),
        r#"{"ok":false,"error":"Missing url"}"#
    );

    let back: BridgeErrorResponse =
        serde_json::from_str(r#"{"ok":false,"error":"Task not found"}"#).unwrap();
    assert!(!back.ok);
    assert_eq!(back.error, "Task not found");
}

#[test]
fn every_bridge_dto_round_trips_without_snake_case_keys() {
    // Sweep: serialize one representative value of each bridge DTO,
    // assert no snake_case key appears anywhere at the top level,
    // and assert the value survives a JSON round trip unchanged.
    macro_rules! check {
        ($value:expr) => {{
            let value = $value;
            let json = serde_json::to_value(&value).unwrap();
            assert_no_snake_case_keys(&json);
            let text = serde_json::to_string(&value).unwrap();
            assert!(
                !text.contains("\"format_id\"")
                    && !text.contains("\"private_to_vault\"")
                    && !text.contains("\"cookies_text\"")
                    && !text.contains("\"audio_only\"")
                    && !text.contains("\"active_count\"")
                    && !text.contains("\"tasks_queued\"")
                    && !text.contains("\"task_id\""),
                "snake_case field name leaked into {text}"
            );
            let back: serde_json::Value =
                serde_json::from_str(&text).unwrap();
            assert_eq!(back, json);
        }};
    }

    check!(BridgeHealth::new());
    check!(ShareRequest {
        url: "https://vimeo.com/1".to_string(),
        title: Some("T".to_string()),
        ..ShareRequest::default()
    });
    check!(ExtractRequest {
        url: "https://vimeo.com/1".to_string(),
        title: None,
        cookies_text: Some("c".to_string()),
    });
    check!(BridgeDownloadRequest {
        url: "https://vimeo.com/1".to_string(),
        preset: Some("720p".to_string()),
        format_id: Some("22".to_string()),
        ..BridgeDownloadRequest::default()
    });
    check!(PlayRequest {
        url: "https://vimeo.com/1".to_string(),
        title: None,
        audio_only: true,
    });
    check!(CookiesRequest {
        cookies_text: "c".to_string(),
        set_as_default: true,
    });
    check!(TaskActionRequest {
        task_id: "job-1".to_string(),
        action: "resume".to_string(),
    });
    check!(BridgeQueueItem::from(&sample_job(
        DownloadStatus::Paused,
        12.5
    )));
    check!(BridgeQueueResponse::new(vec![BridgeQueueItem::from(
        &sample_job(DownloadStatus::Queued, 0.0)
    )]));
    check!(BridgeActionResponse::ok("share", "Opened sheet"));
    check!(BridgeErrorResponse::new("boom"));
}
